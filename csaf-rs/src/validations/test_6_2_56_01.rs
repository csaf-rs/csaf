use std::cell::OnceCell;
use std::collections::HashMap;

use crate::csaf::types::csaf_datetime::{CsafDateTime, ValidCsafDateTime};
use crate::csaf_traits::{ActionTrait, Csaf21InvolvementTrait, CsafTrait, DocumentTrait, WithDate};
use crate::schema::csaf2_1::schema::ActionCategory;
use crate::validation::{TestFinding, TestFindingData};

fn create_confirmation_before_action_warning(
    action_index: usize,
    action_id: &str,
    action_date: &str,
    newest_ref_id: &str,
    newest_ref_date: &str,
) -> TestFinding {
    TestFinding::Warning(TestFindingData {
        message: format!(
            "Confirmation action '{action_id}' has date '{action_date}', which is earlier than the date \
             '{newest_ref_date}' of the referenced action '{newest_ref_id}'"
        ),
        instance_path: format!("/document/involvement/actions/{action_index}/date"),
    })
}

/// 6.2.56.1 Confirmation before Action
///
/// For each item in `$.document.involvement.actions[*]` with the `category` value of `confirmation`
/// it SHALL be tested that the `date` is later than or equal to the newest `date` of all actions
/// referenced through `referenced_action_ids`. Dates are compared in UTC.
pub fn test_6_2_56_1_confirmation_before_action(doc: &impl CsafTrait) -> Result<(), Vec<TestFinding>> {
    // check if involvement is present, if not, skip the test
    let Some(involvement) = doc.get_document().get_involvement() else {
        return Ok(());
    };

    // nothing to compare without a confirmation that references other actions
    let has_candidate = involvement.get_actions().any(|action| {
        action.get_category() == ActionCategory::Confirmation && action.get_referenced_action_ids().is_some()
    });
    if !has_candidate {
        return Ok(());
    }

    let actions: Vec<_> = involvement.get_actions().collect();

    // first action index per action ID, a duplicate ID keeps the first action
    let mut index_by_id: HashMap<&str, usize> = HashMap::with_capacity(actions.len());
    for (action_index, action) in actions.iter().enumerate() {
        index_by_id.entry(action.get_action_id()).or_insert(action_index);
    }

    // dates are parsed lazily, at most once per action
    let dates: Vec<OnceCell<CsafDateTime>> = (0..actions.len()).map(|_| OnceCell::new()).collect();
    let date_of = |action_index: usize| dates[action_index].get_or_init(|| actions[action_index].get_date());

    let mut findings: Option<Vec<TestFinding>> = None;

    for (action_index, action) in actions.iter().enumerate() {
        if action.get_category() != ActionCategory::Confirmation {
            continue;
        }
        let Some(referenced_action_ids) = action.get_referenced_action_ids() else {
            continue;
        };
        // invalid dates are reported by other tests
        let CsafDateTime::Valid(action_date) = date_of(action_index) else {
            continue;
        };

        // find the newest date among the referenced actions
        let mut newest: Option<(&str, &ValidCsafDateTime)> = None;
        for referenced_action_id in referenced_action_ids {
            let Some(&referenced_index) = index_by_id.get(referenced_action_id) else {
                continue;
            };
            let CsafDateTime::Valid(referenced_date) = date_of(referenced_index) else {
                continue;
            };
            if newest.is_none_or(|(_, newest_date)| referenced_date > newest_date) {
                newest = Some((referenced_action_id, referenced_date));
            }
        }

        // ordering compares instants, so no UTC conversion is needed
        if let Some((newest_ref_id, newest_ref_date)) = newest
            && action_date < newest_ref_date
        {
            findings
                .get_or_insert_default()
                .push(create_confirmation_before_action_warning(
                    action_index,
                    action.get_action_id(),
                    action_date.get_raw_string(),
                    newest_ref_id,
                    newest_ref_date.get_raw_string(),
                ));
        }
    }

    findings.map_or(Ok(()), Err)
}

crate::test_validation::impl_validator!(
    csaf2_1,
    ValidatorForTest6_2_56_1,
    test_6_2_56_1_confirmation_before_action
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::csaf2_1::testcases::ExpectedResults_6_2_56_1 as ExpectedResults;
    use crate::csaf2_1::testcases::TESTS_2_1;

    #[test]
    fn test_test_6_2_56_1() {
        TESTS_2_1.test_6_2_56_1.expect(ExpectedResults {
            case_01: Err(vec![create_confirmation_before_action_warning(
                1,
                "ACN-2",
                "2024-01-02T15:00:00Z",
                "ACN-1",
                "2024-01-11T09:00:00Z",
            )]),
            case_02: Err(vec![create_confirmation_before_action_warning(
                2,
                "ACN-3",
                "2024-01-02T13:08:00+15:09",
                "ACN-4",
                "2024-01-01T15:00:00-07:01",
            )]),
            case_11: Ok(()),
            case_12: Ok(()),
        });
    }
}
