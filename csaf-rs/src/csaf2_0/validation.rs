use std::collections::HashSet;
use std::fmt::Display;
use std::str::FromStr;
use std::sync::OnceLock;

use crate::csaf::raw::{RawDocument, RawValidatable};
use crate::csaf2_0::testcases::*;
use crate::schema::csaf2_0::schema::CommonSecurityAdvisoryFramework;
use crate::test_validation::TestValidator;
use crate::validation::{CsafError, TestFinding, TestResult, TestResultStatus, Validatable, ValidationError};
use crate::validations::test_schema::validate_schema_csaf_2_0;

fn to_test_result(test_id: &str, result: Option<Result<(), Vec<crate::validation::TestFinding>>>) -> TestResult {
    TestResult {
        test_id: test_id.to_string(),
        status: match result {
            None => TestResultStatus::NotFound,
            Some(Ok(())) => TestResultStatus::Success,
            Some(Err(data)) => TestResultStatus::Failure {
                errors: data
                    .iter()
                    .filter(|f| matches!(f, TestFinding::Error(_)))
                    .map(ValidationError::from)
                    .collect(),
                warnings: data
                    .iter()
                    .filter(|f| matches!(f, TestFinding::Warning(_)))
                    .map(ValidationError::from)
                    .collect(),
                infos: data
                    .iter()
                    .filter(|f| matches!(f, TestFinding::Information(_)))
                    .map(ValidationError::from)
                    .collect(),
            },
        },
    }
}

const PRESET_NAME_SCHEMA: &str = "schema";
const PRESET_NAME_MANDATORY: &str = "mandatory";
const PRESET_NAME_OPTIONAL: &str = "optional";
const PRESET_NAME_INFORMATIVE: &str = "informative";
const PRESET_NAME_BASIC: &str = "basic";
const PRESET_NAME_EXTENDED: &str = "extended";
const PRESET_NAME_FULL: &str = "full";

#[derive(Clone, serde::Deserialize, serde::Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Preset {
    Schema,
    Mandatory,
    Optional,
    Informative,
    Basic,
    Extended,
    Full,
}

impl Preset {
    pub fn as_str(&self) -> &str {
        match self {
            Preset::Schema => PRESET_NAME_SCHEMA,
            Preset::Mandatory => PRESET_NAME_MANDATORY,
            Preset::Optional => PRESET_NAME_OPTIONAL,
            Preset::Informative => PRESET_NAME_INFORMATIVE,
            Preset::Basic => PRESET_NAME_BASIC,
            Preset::Extended => PRESET_NAME_EXTENDED,
            Preset::Full => PRESET_NAME_FULL,
        }
    }
}

impl Display for Preset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl FromStr for Preset {
    type Err = CsafError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            PRESET_NAME_SCHEMA => Ok(Preset::Schema),
            PRESET_NAME_MANDATORY => Ok(Preset::Mandatory),
            PRESET_NAME_OPTIONAL => Ok(Preset::Optional),
            PRESET_NAME_INFORMATIVE => Ok(Preset::Informative),
            PRESET_NAME_BASIC => Ok(Preset::Basic),
            PRESET_NAME_EXTENDED => Ok(Preset::Extended),
            PRESET_NAME_FULL => Ok(Preset::Full),
            other => Err(CsafError::InvalidPreset {
                preset: other.to_string(),
            }),
        }
    }
}

/// Lazily-built set of all known test IDs (schema + mandatory + recommended + informative)
/// for O(1) membership lookups, instead of scanning the individual arrays linearly on
/// every `has_test` call.
static KNOWN_TESTS: OnceLock<HashSet<&'static str>> = OnceLock::new();

fn known_tests() -> &'static HashSet<&'static str> {
    KNOWN_TESTS.get_or_init(|| {
        let mut set: HashSet<&'static str> =
            HashSet::with_capacity(1 + MANDATORY_TESTS.len() + RECOMMENDED_TESTS.len() + INFORMATIVE_TESTS.len());
        set.insert(Preset::Schema.as_str());
        set.extend(MANDATORY_TESTS.iter().copied());
        set.extend(RECOMMENDED_TESTS.iter().copied());
        set.extend(INFORMATIVE_TESTS.iter().copied());
        set
    })
}

impl Validatable for CommonSecurityAdvisoryFramework {
    fn get_presets() -> Vec<&'static str> {
        vec![
            Preset::Schema.as_str(),
            Preset::Mandatory.as_str(),
            Preset::Optional.as_str(),
            Preset::Informative.as_str(),
            Preset::Basic.as_str(),
            Preset::Extended.as_str(),
            Preset::Full.as_str(),
        ]
    }

    fn tests_in_preset(preset: &str) -> Result<Vec<&'static str>, CsafError> {
        match preset.parse::<Preset>() {
            Ok(Preset::Schema) => Ok(vec![Preset::Schema.as_str()]),
            Ok(Preset::Mandatory) => Ok(mandatory_tests()),
            Ok(Preset::Optional) => Ok(recommended_tests()),
            Ok(Preset::Informative) => Ok(informative_tests()),
            Ok(Preset::Basic) => Ok([vec![Preset::Schema.as_str()], mandatory_tests()].concat()),
            Ok(Preset::Extended) => {
                Ok([vec![Preset::Schema.as_str()], mandatory_tests(), recommended_tests()].concat())
            },
            Ok(Preset::Full) => Ok([
                vec![Preset::Schema.as_str()],
                mandatory_tests(),
                recommended_tests(),
                informative_tests(),
            ]
            .concat()),
            Err(err) => Err(err),
        }
    }

    fn get_tests() -> Vec<(&'static str, &'static str)> {
        let mut tests =
            Vec::with_capacity(1 + MANDATORY_TESTS.len() + RECOMMENDED_TESTS.len() + INFORMATIVE_TESTS.len());

        tests.push((Preset::Schema.as_str(), Preset::Schema.as_str()));
        tests.extend(
            MANDATORY_TESTS
                .iter()
                .copied()
                .map(|id| (id, Preset::Mandatory.as_str())),
        );
        tests.extend(
            RECOMMENDED_TESTS
                .iter()
                .copied()
                .map(|id| (id, Preset::Optional.as_str())),
        );
        tests.extend(
            INFORMATIVE_TESTS
                .iter()
                .copied()
                .map(|id| (id, Preset::Informative.as_str())),
        );

        tests
    }

    fn has_test(test_id: &str) -> bool {
        known_tests().contains(test_id)
    }

    fn run_test(&self, test_id: &str) -> TestResult {
        to_test_result(
            test_id,
            match test_id {
                // mandatory tests
                "6.1.1" => Some(ValidatorForTest6_1_1.validate(self)),
                "6.1.2" => Some(ValidatorForTest6_1_2.validate(self)),
                "6.1.3" => Some(ValidatorForTest6_1_3.validate(self)),
                "6.1.4" => Some(ValidatorForTest6_1_4.validate(self)),
                "6.1.5" => Some(ValidatorForTest6_1_5.validate(self)),
                "6.1.6" => Some(ValidatorForTest6_1_6.validate(self)),
                "6.1.7" => Some(ValidatorForTest6_1_7.validate(self)),
                "6.1.8" => Some(ValidatorForTest6_1_8.validate(self)),
                "6.1.9" => Some(ValidatorForTest6_1_9.validate(self)),
                "6.1.10" => Some(ValidatorForTest6_1_10.validate(self)),
                "6.1.11" => Some(ValidatorForTest6_1_11.validate(self)),
                "6.1.12" => Some(ValidatorForTest6_1_12.validate(self)),
                "6.1.13" => Some(ValidatorForTest6_1_13.validate(self)),
                "6.1.14" => Some(ValidatorForTest6_1_14.validate(self)),
                "6.1.15" => {
                    // see below in RawValidatable
                    return TestResult {
                        test_id: test_id.to_string(),
                        status: TestResultStatus::Skipped,
                    };
                },
                "6.1.16" => Some(ValidatorForTest6_1_16.validate(self)),
                "6.1.17" => Some(ValidatorForTest6_1_17.validate(self)),
                "6.1.18" => Some(ValidatorForTest6_1_18.validate(self)),
                "6.1.19" => Some(ValidatorForTest6_1_19.validate(self)),
                "6.1.20" => Some(ValidatorForTest6_1_20.validate(self)),
                "6.1.21" => Some(ValidatorForTest6_1_21.validate(self)),
                "6.1.22" => Some(ValidatorForTest6_1_22.validate(self)),
                "6.1.23" => Some(ValidatorForTest6_1_23.validate(self)),
                "6.1.24" => Some(ValidatorForTest6_1_24.validate(self)),
                "6.1.25" => Some(ValidatorForTest6_1_25.validate(self)),
                "6.1.26" => Some(ValidatorForTest6_1_26.validate(self)),
                "6.1.27.1" => Some(ValidatorForTest6_1_27_1.validate(self)),
                "6.1.27.2" => {
                    // see below in RawValidatable
                    return TestResult {
                        test_id: test_id.to_string(),
                        status: TestResultStatus::Skipped,
                    };
                },
                "6.1.27.3" => Some(ValidatorForTest6_1_27_3.validate(self)),
                "6.1.27.4" => Some(ValidatorForTest6_1_27_4.validate(self)),
                "6.1.27.5" => Some(ValidatorForTest6_1_27_5.validate(self)),
                "6.1.27.6" => Some(ValidatorForTest6_1_27_6.validate(self)),
                "6.1.27.7" => Some(ValidatorForTest6_1_27_7.validate(self)),
                "6.1.27.8" => Some(ValidatorForTest6_1_27_8.validate(self)),
                "6.1.27.9" => Some(ValidatorForTest6_1_27_9.validate(self)),
                "6.1.27.10" => Some(ValidatorForTest6_1_27_10.validate(self)),
                "6.1.27.11" => Some(ValidatorForTest6_1_27_11.validate(self)),
                "6.1.28" => Some(ValidatorForTest6_1_28.validate(self)),
                "6.1.29" => Some(ValidatorForTest6_1_29.validate(self)),
                "6.1.30" => Some(ValidatorForTest6_1_30.validate(self)),
                "6.1.31" => Some(ValidatorForTest6_1_31.validate(self)),
                "6.1.32" => Some(ValidatorForTest6_1_32.validate(self)),
                "6.1.33" => Some(ValidatorForTest6_1_33.validate(self)),
                // optional
                "6.2.1" => Some(ValidatorForTest6_2_1.validate(self)),
                "6.2.2" => Some(ValidatorForTest6_2_2.validate(self)),
                "6.2.3" => Some(ValidatorForTest6_2_3.validate(self)),
                "6.2.4" => Some(ValidatorForTest6_2_4.validate(self)),
                "6.2.5" => Some(ValidatorForTest6_2_5.validate(self)),
                "6.2.6" => Some(ValidatorForTest6_2_6.validate(self)),
                "6.2.7" => Some(ValidatorForTest6_2_7.validate(self)),
                "6.2.8" => Some(ValidatorForTest6_2_8.validate(self)),
                "6.2.9" => Some(ValidatorForTest6_2_9.validate(self)),
                "6.2.10" => Some(ValidatorForTest6_2_10.validate(self)),
                "6.2.11" => Some(ValidatorForTest6_2_11.validate(self)),
                "6.2.12" => {
                    // see below in RawValidatable
                    return TestResult {
                        test_id: test_id.to_string(),
                        status: TestResultStatus::Skipped,
                    };
                },
                "6.2.13" => {
                    // see below in RawValidatable
                    return TestResult {
                        test_id: test_id.to_string(),
                        status: TestResultStatus::Skipped,
                    };
                },
                "6.2.14" => Some(ValidatorForTest6_2_14.validate(self)),
                "6.2.15" => Some(ValidatorForTest6_2_15.validate(self)),
                "6.2.16" => Some(ValidatorForTest6_2_16.validate(self)),
                "6.2.17" => Some(ValidatorForTest6_2_17.validate(self)),
                "6.2.18" => Some(ValidatorForTest6_2_18.validate(self)),
                "6.2.19" => Some(ValidatorForTest6_2_19.validate(self)),
                "6.2.20" => {
                    // see below in RawValidatable
                    return TestResult {
                        test_id: test_id.to_string(),
                        status: TestResultStatus::Skipped,
                    };
                },
                // informative tests
                "6.3.1" => Some(ValidatorForTest6_3_1.validate(self)),
                "6.3.2" => Some(ValidatorForTest6_3_2.validate(self)),
                "6.3.3" => {
                    // see below in RawValidatable
                    return TestResult {
                        test_id: test_id.to_string(),
                        status: TestResultStatus::Skipped,
                    };
                },
                "6.3.4" => Some(ValidatorForTest6_3_4.validate(self)),
                "6.3.5" => Some(ValidatorForTest6_3_5.validate(self)),
                "6.3.6" => None, // Some(ValidatorForTest6_3_6.validate(self)),
                "6.3.7" => None, // Some(ValidatorForTest6_3_7.validate(self)),
                "6.3.8" => None, // Some(ValidatorForTest6_3_8.validate(self)),
                "6.3.9" => Some(ValidatorForTest6_3_9.validate(self)),
                "6.3.10" => Some(ValidatorForTest6_3_10.validate(self)),
                "6.3.11" => Some(ValidatorForTest6_3_11.validate(self)),
                _ => None,
            },
        )
    }
}

impl RawValidatable for RawDocument<CommonSecurityAdvisoryFramework> {
    fn run_raw_test(&self, test_id: &str) -> TestResult {
        to_test_result(
            test_id,
            match test_id {
                PRESET_NAME_SCHEMA => Some(validate_schema_csaf_2_0(self)),
                "6.1.15" => Some(ValidatorForTest6_1_15.validate(self)),
                "6.1.27.2" => Some(ValidatorForTest6_1_27_2.validate(self)),
                "6.2.12" => Some(ValidatorForTest6_2_12.validate(self)),
                "6.2.13" => Some(ValidatorForTest6_2_13.validate(self)),
                "6.2.20" => Some(ValidatorForTest6_2_20.validate(self)),
                "6.3.3" => Some(ValidatorForTest6_3_3.validate(self)),
                _ => None,
            },
        )
    }
}
