use std::collections::{HashMap, HashSet};

use crate::csaf::enums::category_of_the_relationship::CategoryOfTheRelationship;
use crate::csaf::types::csaf_document_category::CsafDocumentCategory;
use crate::csaf_traits::{
    BranchTrait, CategoryOfTheBranch, CsafTrait, DocumentTrait, ProductPathTrait, ProductStatusTrait, ProductTrait,
    ProductTreeTrait, VulnerabilityTrait,
};
use crate::validation::{TestFinding, TestFindingData};
use crate::validations::utils::document_category_test_config::DocumentCategoryTestConfig;
use itertools::Itertools;

const PROFILE_TEST_CONFIG: DocumentCategoryTestConfig =
    DocumentCategoryTestConfig::new().csaf21(&[CsafDocumentCategory::CsafSecurityAdvisory]);

fn create_missing_corresponding_affected_products_error(vulnerability_index: usize, product_id: &str) -> TestFinding {
    TestFinding::Error(TestFindingData {
        message: format!(
            "Every product of a vulnerability with in the product status group 'fixed' must have a corresponding product version in the product status group 'affected' in the same vulnerability. {product_id} is missing a corresponding product"
        ),
        instance_path: format!("/vulnerabilities/{vulnerability_index}/product_status"),
    })
}

/// Returns all product IDs in a product_status's fixed group
fn get_fixed_group(product_status: &impl ProductStatusTrait) -> Vec<&str> {
    product_status
        .get_fixed()
        .into_iter()
        .flatten()
        .chain(product_status.get_first_fixed().into_iter().flatten())
        .unique()
        .collect()
}

/// Returns all product IDs in a product_status's affected group
fn get_affected_group(product_status: &impl ProductStatusTrait) -> HashSet<&str> {
    product_status
        .get_known_affected()
        .into_iter()
        .flatten()
        .chain(product_status.get_first_affected().into_iter().flatten())
        .chain(product_status.get_last_affected().into_iter().flatten())
        .collect()
}

/// Returns a mapping of vulnerability indices to their fixed and affected product IDs
fn extract_vulnerability_related_products<T: VulnerabilityTrait>(
    vulnerabilities: &[T],
) -> Vec<(usize, Vec<&str>, HashSet<&str>)> {
    vulnerabilities
        .iter()
        .enumerate()
        .filter_map(|(vulnerability_idx, vulnerability)| {
            vulnerability
                .get_product_status()
                .map(|product_status| (vulnerability_idx, product_status))
        })
        .filter_map(|(idx, product_status)| {
            let fixed = get_fixed_group(product_status);
            if fixed.is_empty() {
                None
            } else {
                Some((idx, fixed, get_affected_group(product_status)))
            }
        })
        .collect::<Vec<_>>()
}

/// Maps product IDs to the branch path of their `product_name` parent
fn determine_product_branch_mapping<'a, 'b, FPN: ProductTrait + 'a, B: BranchTrait<FPN>>(
    leaf_paths: &'b [(Vec<&'a B>, Vec<usize>)],
) -> HashMap<&'a str, &'b [usize]> {
    leaf_paths
        .iter()
        .filter_map(|(branches, idxs)| {
            let product_id = branches
                .last()
                .and_then(|branch| branch.get_product().map(|product| product.get_product_id()))?;
            // In the following we assume that the recommended order is kept as described in 3.1.3
            // and that fixed products belong to the same product_name subtree
            let product_name_branch = branches
                .iter()
                .position(|branch| branch.get_category() == CategoryOfTheBranch::ProductName)?;

            Some((product_id, &idxs[..=product_name_branch]))
        })
        .collect::<HashMap<&str, &[usize]>>()
}

/// Creates an upwards graph for product paths containing a subpath with the `installed_with`
/// relationship including the product referenced by that relationship.
fn build_installed_with_graph<'a, FPN: ProductTrait + 'a, PP: ProductPathTrait<FPN>>(
    product_paths: &'a [PP],
) -> HashMap<&'a str, Vec<&'a str>> {
    let mut graph: HashMap<&str, Vec<&str>> = HashMap::new();

    for path in product_paths {
        let subpath_references = path.get_subpath_product_references_with_category();
        let mut installed_with_references = subpath_references
            .iter()
            .filter(|(category, _)| *category == CategoryOfTheRelationship::InstalledWith)
            .peekable();
        if installed_with_references.peek().is_none() {
            continue;
        }

        let beginning_product_reference = path.get_beginning_product_reference();
        let product_id = path.get_full_product_name().get_product_id();
        graph.entry(product_id).or_default().push(beginning_product_reference);
        for (_, installed_with_subpath) in installed_with_references {
            graph.entry(*installed_with_subpath).or_default().push(product_id);
        }
    }

    for ancestors in graph.values_mut() {
        ancestors.sort_unstable();
        ancestors.dedup();
    }

    graph
}

/// Returns true if an affected product is reachable from `start` (excluding `start` itself)
/// via the `installed_with` graph
fn reaches_affected_product(start: &str, graph: &HashMap<&str, Vec<&str>>, affected: &HashSet<&str>) -> bool {
    if graph.is_empty() || !graph.contains_key(start) {
        return false;
    }

    let mut stack = vec![start];
    let mut visited = HashSet::new();

    while let Some(current) = stack.pop() {
        let Some(ancestors) = graph.get(current) else {
            continue;
        };
        for &ancestor in ancestors {
            if ancestor != start && visited.insert(ancestor) {
                if affected.contains(ancestor) {
                    return true;
                }
                stack.push(ancestor);
            }
        }
    }

    false
}

/// Corresponding products represented as equivalence classes instead of a pairwise relation.
///
/// Two different products correspond if they share a branch group or a path group. Products
/// related via `installed_with` are resolved lazily using the graph.
struct CorrespondingProducts<'a> {
    /// Product ID -> group of products below the same `product_name` branch (or all
    /// `full_product_names` if no such branch exists)
    branch_groups: HashMap<&'a str, usize>,
    /// Product ID -> group of products created by product paths with equal context and
    /// corresponding beginning products
    path_groups: HashMap<&'a str, usize>,
    installed_with_graph: HashMap<&'a str, Vec<&'a str>>,
}

/// Per vulnerability lookup of the affected products
struct AffectedLookup<'a> {
    affected: HashSet<&'a str>,
    branch_group_counts: HashMap<usize, usize>,
    path_group_counts: HashMap<usize, usize>,
}

impl<'a> CorrespondingProducts<'a> {
    fn affected_lookup(&self, affected: HashSet<&'a str>) -> AffectedLookup<'a> {
        let mut branch_group_counts = HashMap::new();
        let mut path_group_counts = HashMap::new();
        for &product in &affected {
            if let Some(&group) = self.branch_groups.get(product) {
                *branch_group_counts.entry(group).or_insert(0) += 1;
            }
            if let Some(&group) = self.path_groups.get(product) {
                *path_group_counts.entry(group).or_insert(0) += 1;
            }
        }
        AffectedLookup {
            affected,
            branch_group_counts,
            path_group_counts,
        }
    }

    /// Checks whether a product different from `product_id` that corresponds to it is affected
    fn has_corresponding_affected(&self, product_id: &str, lookup: &AffectedLookup) -> bool {
        let own = usize::from(lookup.affected.contains(product_id));
        let has_peer = |groups: &HashMap<&str, usize>, counts: &HashMap<usize, usize>| {
            groups
                .get(product_id)
                .and_then(|group| counts.get(group))
                .is_some_and(|count| count - own > 0)
        };

        has_peer(&self.branch_groups, &lookup.branch_group_counts)
            || has_peer(&self.path_groups, &lookup.path_group_counts)
            || reaches_affected_product(product_id, &self.installed_with_graph, &lookup.affected)
    }
}

/// Determines the groups of corresponding products in linear time
fn determine_corresponding_products(doc: &impl CsafTrait) -> Option<CorrespondingProducts<'_>> {
    let product_tree = doc.get_product_tree()?;

    // Corresponding versions are usually in the same branches element
    // We assume this means, when following the recommended branches structure, that they are
    // below the same `product_name` branch
    let leaf_paths = product_tree.collect_leaf_paths();
    let product_branch_mapping = determine_product_branch_mapping(&leaf_paths);

    let mut branch_groups: HashMap<&str, usize> = HashMap::new();
    if product_branch_mapping.is_empty() {
        // If no such branch exists assume that all full_product_names are related with each other
        for product in product_tree.get_full_product_names() {
            branch_groups.insert(product.get_product_id(), 0);
        }
    } else {
        let mut group_ids: HashMap<&[usize], usize> = HashMap::new();
        for (&product_id, &product_name_branch) in &product_branch_mapping {
            let next_id = group_ids.len();
            let group = *group_ids.entry(product_name_branch).or_insert(next_id);
            branch_groups.insert(product_id, group);
        }
    }

    // Product paths with the same context whose beginning products are in the same branch group
    // correspond. This only depends on the branch groups, not on the iteration order.
    let mut path_group_ids = HashMap::new();
    let mut path_groups: HashMap<&str, usize> = HashMap::new();
    for path in product_tree.get_product_paths() {
        let Some(&beginning_group) = branch_groups.get(path.get_beginning_product_reference()) else {
            continue;
        };
        let key = (path.get_subpath_product_references_with_category(), beginning_group);
        let next_id = path_group_ids.len();
        let group = *path_group_ids.entry(key).or_insert(next_id);
        path_groups.insert(path.get_full_product_name().get_product_id(), group);
    }

    // For a product path including the installed_with relationship the product path leading to but
    // not including the relationship is a corresponding product. Such product path could also be
    // just the product identified by beginning_product_reference if the first subpath element has
    // the category installed_with
    let installed_with_graph = build_installed_with_graph(product_tree.get_product_paths());

    Some(CorrespondingProducts {
        branch_groups,
        path_groups,
        installed_with_graph,
    })
}

/// 6.1.27.13 Corresponding Affected Products
///
/// For each product listed in the product status group fixed (`fixed`, `first_fixed`) in any vulnerability, it SHALL be
/// tested that a corresponding version of the product is listed as affected (`first_affected`, `known_affected`, `last_affected`) in the same vulnerability.
///
/// For a product path including the installed_with relationship the product path leading to but not
/// including the relationship is a corresponding product. Such product path could also be just the
/// product identified by beginning_product_reference if the first subpath element has the category installed_with.
///
/// "Corresponding products" are identified in this test by checking if they are within the same
/// subtree of a `product_name` categorized branch.
/// Indirections using product paths are taken into consideration, where a product id of a product
/// task is fanned-out to its beginning product reference and the IDs in its subpaths.
pub fn test_6_1_27_13_corresponding_affected_products(doc: &impl CsafTrait) -> Result<(), Vec<TestFinding>> {
    if !PROFILE_TEST_CONFIG.matches_category_with_csaf_version(
        doc.get_document().get_csaf_version(),
        &doc.get_document().get_category(),
    ) {
        return Ok(()); // ToDo generate skipped Test finding #409
    }

    let mut vulnerability_related_products = extract_vulnerability_related_products(doc.get_vulnerabilities());

    if vulnerability_related_products.is_empty() {
        // No vulnerabilities don't require affected products
        // No fixed products don't require affected products
        return Ok(());
    }

    let mut findings = Vec::new();

    // Report all vulnerabilities with fixed products, but no affected_products
    // Filter them out to avoid duplicates later
    vulnerability_related_products.retain(|(vulnerability_idx, fixed_products, affected_products)| {
        let mut retain = true;
        for fixed_product in fixed_products {
            if affected_products.is_empty() {
                findings.push(create_missing_corresponding_affected_products_error(
                    *vulnerability_idx,
                    fixed_product,
                ));
                retain = false;
            }
        }
        retain
    });

    let Some(corresponding_products) = determine_corresponding_products(doc) else {
        // No products where identified with the product tree's branches or paths, TODO: #409
        return if findings.is_empty() { Ok(()) } else { Err(findings) };
    };

    for (vulnerability_idx, fixed_products, affected_products) in vulnerability_related_products {
        let lookup = corresponding_products.affected_lookup(affected_products);
        for fixed_product in fixed_products {
            if !corresponding_products.has_corresponding_affected(fixed_product, &lookup) {
                findings.push(create_missing_corresponding_affected_products_error(
                    vulnerability_idx,
                    fixed_product,
                ));
            }
        }
    }

    if findings.is_empty() { Ok(()) } else { Err(findings) }
}

crate::test_validation::impl_validator!(
    csaf2_1,
    ValidatorForTest6_1_27_13,
    test_6_1_27_13_corresponding_affected_products
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::csaf2_1::testcases::ExpectedResults_6_1_27_13 as ExpectedResults;
    use crate::csaf2_1::testcases::TESTS_2_1;

    #[test]
    fn test_test_6_1_27_13() {
        let vulnerability_without_affected_products = Err(vec![create_missing_corresponding_affected_products_error(
            0,
            "CSAFPID-9080700",
        )]);
        let two_vulnerabilities_one_without_fixed_products_one_with_fixed_products_but_no_affected_products =
            Err(vec![create_missing_corresponding_affected_products_error(
                0,
                "CSAFPID-9080700",
            )]);
        // In case 04 the Product consisting of B (0.8.15) installed on A (4.2) is listed as fixed.
        // The Product consisting of B (0.8.14) installed on A (4.1) is listed as affected
        // These seem related, but it is required, that a product exists, that fixes both B (0.8.14)
        // and A (4.1) so the cartesian product is required that an affected product exists for
        // B (0.8.15) + A (4.2) and B (0.8.15) + A (4.1) which is the case in case 14
        //
        // Case 04:
        // Fixed    Affected
        // 9080705  Missing
        // Missing  9080706
        //
        // Case 14:
        // Fixed    Affected
        // 9080705  9080707
        // 9080708  9080706
        let missing_cross_product_of_affected_and_fixed_product =
            Err(vec![create_missing_corresponding_affected_products_error(
                0,
                "CSAFPID-9080705",
            )]);

        TESTS_2_1.test_6_1_27_13.expect(ExpectedResults {
            case_01: vulnerability_without_affected_products,
            case_02: two_vulnerabilities_one_without_fixed_products_one_with_fixed_products_but_no_affected_products
                .clone(),
            case_03: two_vulnerabilities_one_without_fixed_products_one_with_fixed_products_but_no_affected_products,
            case_04: missing_cross_product_of_affected_and_fixed_product,
            case_11: Ok(()),
            case_12: Ok(()),
            case_13: Ok(()),
            case_14: Ok(()),
            case_15: Ok(()),
            case_16: Ok(()),
        });
    }
}
