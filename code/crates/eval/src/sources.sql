-- List the first publication date and linked campaigns for each source ID.
WITH deliveries AS (
    SELECT d.delivery_id, d.delivery_date, a.campaign_id
    FROM dataset.delivery_report d
    JOIN dataset.ads a USING (ad_id)
), cases AS (
    SELECT case_id, campaign_id FROM dataset.marketing_requests
    UNION
    SELECT case_id, campaign_id FROM dataset.sample_marketing_requests
), records AS (
    SELECT ad_id AS id, NULL::text AS seen, campaign_id FROM dataset.ads
    UNION ALL SELECT delivery_id, delivery_date, campaign_id FROM deliveries
    UNION ALL SELECT s.scope_id, NULL, c.campaign_id
        FROM dataset.case_scopes s LEFT JOIN cases c USING (case_id)
    UNION ALL SELECT o.report_id, o.reported_on, d.campaign_id
        FROM dataset.outcome_reports o LEFT JOIN deliveries d USING (delivery_id)
    UNION ALL SELECT s.report_id, s.reported_on, d.campaign_id
        FROM dataset.secondary_reports s LEFT JOIN deliveries d USING (delivery_id)
    UNION ALL SELECT l.limit_id, l.reported_on, a.campaign_id
        FROM dataset.ad_limits l LEFT JOIN dataset.ads a USING (ad_id)
    UNION ALL SELECT t.comparison_id, t.reported_on, d.campaign_id
        FROM dataset.ab_tests t LEFT JOIN deliveries d USING (delivery_id)
    UNION ALL SELECT t.arm_id, t.reported_on, d.campaign_id
        FROM dataset.ab_tests t LEFT JOIN deliveries d USING (delivery_id)
    UNION ALL SELECT v.segment_report_id, v.reported_on, d.campaign_id
        FROM dataset.video_segment_metrics v LEFT JOIN deliveries d USING (delivery_id)
    UNION ALL SELECT file, NULL, NULL FROM dataset.campaign_briefs
)
SELECT id, min(seen),
       coalesce(array_agg(DISTINCT campaign_id) FILTER (WHERE campaign_id IS NOT NULL), ARRAY[]::text[])
FROM records
GROUP BY id
