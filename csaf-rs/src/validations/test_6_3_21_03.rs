use crate::validation::{TestFinding, TestFindingData};
use crate::validations::utils::raw_json_value_helper::get_json_presence;
use serde_json::Value;
use std::sync::LazyLock;

static DOCUMENT_EXTENSION_INFO: LazyLock<TestFinding> = LazyLock::new(|| {
    TestFinding::Information(TestFindingData {
        message: "The document uses a CSAF Extension.".to_string(),
        instance_path: "/document/x_extensions".to_string(),
    })
});

/// 6.3.21.3 Usage of Extension at Document Level
///
/// It SHALL be tested that the element `$.document.x_extensions` does not exist.
///
/// This test operates on the raw JSON, so that the presence of the element is detected regardless
/// of its value, including values that are schema violations (`null`, empty string, empty object, empty array).
pub fn test_6_3_21_3_usage_of_extension_at_document_level(json: &Value) -> Result<(), Vec<TestFinding>> {
    if get_json_presence("/document/x_extensions", json).is_present() {
        Err(vec![DOCUMENT_EXTENSION_INFO.clone()])
    } else {
        Ok(())
    }
}

crate::test_validation::impl_raw_json_validator!(
    csaf2_1,
    ValidatorForTest6_3_21_3,
    test_6_3_21_3_usage_of_extension_at_document_level
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::csaf2_1::testcases::ExpectedResults_6_3_21_3 as ExpectedResults;
    use crate::csaf2_1::testcases::TESTS_2_1;

    #[test]
    fn test_test_6_3_21_3() {
        // Case 01: extension at document level
        // Case S01: extensions at document level and root level, only the document level is relevant
        // Case S02: x_extensions at document level is null (schema invalid)
        // Case S03: x_extensions at document level is an empty string (schema invalid)
        // Case S04: x_extensions at document level is an empty object (schema invalid)
        // Case S05: x_extensions at document level is an empty array (schema invalid)
        // Case 11: extension at root level, but none at document level
        // Case S11: extensions at every other place (root, product tree branches, full product names,
        //           product paths, vulnerabilities, vulnerability metrics), but not at document level
        TESTS_2_1.test_6_3_21_3.expect(ExpectedResults {
            case_01: Err(vec![DOCUMENT_EXTENSION_INFO.clone()]),
            case_s01: Err(vec![DOCUMENT_EXTENSION_INFO.clone()]),
            case_s02: Err(vec![DOCUMENT_EXTENSION_INFO.clone()]),
            case_s03: Err(vec![DOCUMENT_EXTENSION_INFO.clone()]),
            case_s04: Err(vec![DOCUMENT_EXTENSION_INFO.clone()]),
            case_s05: Err(vec![DOCUMENT_EXTENSION_INFO.clone()]),
            case_11: Ok(()),
            case_s11: Ok(()),
        });
    }
}
