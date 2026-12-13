//! The [`CaseBundle`]: every row one case may use, with cutoff visibility flags.

use crate::load::Dataset;
use crate::model::*;
use serde::Serialize;
use std::collections::BTreeSet;

/// A row with its visibility at the request cutoff.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Visible<T> {
    /// The row.
    pub row: T,
    /// `true` when the row was published (and, for limits, in effect) on or before `as_of`.
    pub visible: bool,
}

/// Everything the engine and the agent may read for one case.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CaseBundle {
    /// The request.
    pub request: Request,
    /// The campaign brief, if found.
    pub brief: Option<Brief>,
    /// Scopes of this case (eligible and not).
    pub scopes: Vec<Scope>,
    /// Scopes of deliveries the question names that are outside the case (reference extracts).
    pub reference_scopes: Vec<Scope>,
    /// Deliveries in the case scopes plus the named reference deliveries.
    pub deliveries: Vec<Delivery>,
    /// Delivery IDs the question names, in order of appearance.
    pub referenced_deliveries: Vec<String>,
    /// Ads of those deliveries plus the other ads of the campaign.
    pub ads: Vec<Ad>,
    /// Outcome and funnel reports of the deliveries.
    pub outcomes: Vec<Visible<OutcomeReport>>,
    /// Secondary reports of the deliveries.
    pub secondaries: Vec<Visible<SecondaryReport>>,
    /// Ad limits in the case scopes.
    pub limits: Vec<Visible<AdLimit>>,
    /// Comparison arms that use the deliveries.
    pub ab_tests: Vec<Visible<AbTestRow>>,
    /// Video segment metrics of the deliveries.
    pub segments: Vec<Visible<VideoSegment>>,
    /// Media index assets of the ads.
    pub media: Vec<MediaAsset>,
    /// Media index frames of the ads' videos.
    pub frames: Vec<MediaFrame>,
}

/// Finds `delivery_<digits>` names in a text, in order, without duplicates.
pub fn delivery_mentions(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("delivery_") {
        let tail = &rest[i + "delivery_".len()..];
        let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
        if !digits.is_empty() {
            let id = format!("delivery_{digits}");
            if !out.contains(&id) {
                out.push(id);
            }
        }
        rest = &rest[i + "delivery_".len()..];
    }
    out
}

impl CaseBundle {
    /// Builds the bundle of one request.
    ///
    /// # Arguments
    /// * `ds` - the loaded dataset.
    /// * `request` - the request to bundle.
    ///
    /// # Returns
    /// The bundle; rows keep their source order, sorted by ID.
    pub fn build(ds: &Dataset, request: &Request) -> CaseBundle {
        let as_of = request.as_of.as_str();
        let scopes: Vec<Scope> = ds
            .scopes
            .iter()
            .filter(|s| s.case_id.as_deref() == Some(request.case_id.as_str()))
            .cloned()
            .collect();
        let scope_ids: BTreeSet<String> = scopes.iter().map(|s| s.scope_id.clone()).collect();
        let referenced_deliveries = delivery_mentions(&request.question);
        // Peer ads of the same campaign: their visible deliveries are reference records the
        // writer may cite when the request names the peer. They never form fundable pairs,
        // because pairs come from the case scopes only.
        let peer_ads: BTreeSet<&str> = ds
            .ads
            .iter()
            .filter(|a| a.campaign_id == request.campaign_id && a.ad_source == "peer")
            .map(|a| a.ad_id.as_str())
            .collect();
        let deliveries: Vec<Delivery> = ds
            .deliveries
            .iter()
            .filter(|d| {
                scope_ids.contains(d.scope_id.as_str())
                    || referenced_deliveries.contains(&d.delivery_id)
                    || (peer_ads.contains(d.ad_id.as_str())
                        && d.delivery_date.as_deref().is_some_and(|x| x <= as_of))
            })
            .cloned()
            .collect();
        let reference_scope_ids: BTreeSet<&str> = deliveries
            .iter()
            .filter(|d| !scope_ids.contains(d.scope_id.as_str()))
            .map(|d| d.scope_id.as_str())
            .collect();
        let reference_scopes = ds
            .scopes
            .iter()
            .filter(|s| reference_scope_ids.contains(s.scope_id.as_str()))
            .cloned()
            .collect();
        let delivery_ids: BTreeSet<&str> = deliveries.iter().map(|d| d.delivery_id.as_str()).collect();
        let ad_ids: BTreeSet<&str> = deliveries.iter().map(|d| d.ad_id.as_str()).collect();
        let ads: Vec<Ad> = ds
            .ads
            .iter()
            .filter(|a| {
                ad_ids.contains(a.ad_id.as_str())
                    || (a.campaign_id == request.campaign_id && a.ad_source == "campaign")
            })
            .cloned()
            .collect();
        let media_paths: BTreeSet<&str> = ads.iter().filter_map(|a| a.media_path.as_deref()).collect();
        let vis = |reported_on: &str| reported_on <= as_of;
        CaseBundle {
            brief: ds
                .briefs
                .iter()
                .find(|b| b.campaign_id.as_deref() == Some(request.campaign_id.as_str()))
                .cloned(),
            scopes,
            reference_scopes,
            outcomes: ds
                .outcomes
                .iter()
                .filter(|o| delivery_ids.contains(o.delivery_id.as_str()))
                .map(|o| Visible {
                    visible: vis(&o.reported_on),
                    row: o.clone(),
                })
                .collect(),
            secondaries: ds
                .secondaries
                .iter()
                .filter(|o| delivery_ids.contains(o.delivery_id.as_str()))
                .map(|o| Visible {
                    visible: vis(&o.reported_on),
                    row: o.clone(),
                })
                .collect(),
            limits: ds
                .limits
                .iter()
                .filter(|l| scope_ids.contains(l.scope_id.as_str()))
                .map(|l| Visible {
                    visible: vis(&l.reported_on) && l.effective_on.as_str() <= as_of,
                    row: l.clone(),
                })
                .collect(),
            ab_tests: ds
                .ab_tests
                .iter()
                .filter(|t| delivery_ids.contains(t.delivery_id.as_str()))
                .map(|t| Visible {
                    visible: vis(&t.reported_on),
                    row: t.clone(),
                })
                .collect(),
            segments: ds
                .segments
                .iter()
                .filter(|s| delivery_ids.contains(s.delivery_id.as_str()))
                .map(|s| Visible {
                    visible: vis(&s.reported_on),
                    row: s.clone(),
                })
                .collect(),
            media: ds
                .media
                .iter()
                .filter(|m| media_paths.contains(m.media_path.as_str()))
                .cloned()
                .collect(),
            frames: ds
                .frames
                .iter()
                .filter(|f| media_paths.contains(f.media_path.as_str()))
                .cloned()
                .collect(),
            deliveries,
            referenced_deliveries,
            ads,
            request: request.clone(),
        }
    }

    /// Returns the eligible scopes.
    pub fn eligible_scopes(&self) -> impl Iterator<Item = &Scope> {
        self.scopes.iter().filter(|s| s.eligible)
    }

    /// Finds an ad by ID.
    pub fn ad(&self, ad_id: &str) -> Option<&Ad> {
        self.ads.iter().find(|a| a.ad_id == ad_id)
    }

    /// Finds a scope by ID among case and reference scopes.
    pub fn scope(&self, scope_id: &str) -> Option<&Scope> {
        self.scopes
            .iter()
            .chain(&self.reference_scopes)
            .find(|s| s.scope_id == scope_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_delivery_mentions() {
        assert_eq!(
            delivery_mentions("Use delivery_1963 as the reference; compare delivery_7 and delivery_1963."),
            vec!["delivery_1963".to_owned(), "delivery_7".to_owned()]
        );
    }
}
