-- Pool spend and independently select one report per delivery and metric.
SELECT sum(d.spend_usd),
       CASE WHEN count(*) = count(o.count) THEN sum(o.count)::float8 END,
       CASE WHEN count(*) = count(s.numerator) THEN sum(s.numerator)::float8 END,
       CASE WHEN count(*) = count(s.denominator) THEN sum(s.denominator)::float8 END,
       coalesce(bool_or(o.report_id IS NOT NULL AND o.count IS NULL), false),
       coalesce(bool_or(s.report_id IS NOT NULL AND s.numerator IS NULL), false),
       min(f.report_id)
FROM dataset.delivery_report d
LEFT JOIN LATERAL (
    SELECT report_id, count
    FROM dataset.outcome_reports
    WHERE delivery_id = d.delivery_id AND event = $4 AND stage = 'outcome'
      AND reported_on <= $3
    ORDER BY (coalesce(measurement_definition, '') ILIKE ANY (
        ARRAY['Operational dashboard%', 'Dashboard placeholder%', '%planning deck%']
    )), reported_on DESC, report_id DESC
    LIMIT 1
) o ON true
LEFT JOIN LATERAL (
    SELECT report_id, numerator, denominator
    FROM dataset.secondary_reports
    WHERE delivery_id = d.delivery_id AND metric = $5 AND reported_on <= $3
    ORDER BY reported_on DESC, report_id DESC
    LIMIT 1
) s ON true
LEFT JOIN LATERAL (
    SELECT report_id
    FROM dataset.secondary_reports
    WHERE delivery_id = d.delivery_id AND metric = $5 AND reported_on > $3
    ORDER BY reported_on, report_id
    LIMIT 1
) f ON true
WHERE d.ad_id = $1 AND d.scope_id = $2 AND d.delivery_date <= $3
