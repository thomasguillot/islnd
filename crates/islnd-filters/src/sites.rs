use adblock::url_parser::{ResolvesDomain, set_domain_resolver};

/// The crate panics on `$to=` without one. The list of public suffixes would add a megabyte, and
/// only its blocking engine needs that.
struct Sites;

impl ResolvesDomain for Sites {
    fn get_host_domain(&self, host: &str) -> (usize, usize) {
        (0, host.len())
    }
}

pub(crate) fn resolve() {
    let _ = set_domain_resolver(Box::new(Sites));
}
