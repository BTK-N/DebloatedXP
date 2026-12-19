//! Default component selection for the installer window and `install all`.

pub(crate) fn selected_by_default(_name: &str, _installed: bool) -> bool {
    true
}

/// The "Express" choice of the window: all recommended components, and everything already installed stays.
pub(crate) fn express_pick(name: &str, bulk: bool, installed: bool) -> bool {
    installed || (bulk && selected_by_default(name, false))
}

/// What the window's button does with the switches: (to remove, to install). A switch says "I want this installed", so
/// only the difference is touched. `rows` is in install order; removal runs backwards.
pub(crate) fn plan(rows: &[usize], installed: impl Fn(usize) -> bool, wanted: impl Fn(usize) -> bool) -> (Vec<usize>, Vec<usize>) {
    let remove = rows.iter().rev().copied().filter(|&i| installed(i) && !wanted(i)).collect();
    let install = rows.iter().copied().filter(|&i| !installed(i) && wanted(i)).collect();
    (remove, install)
}

/// Coupled component switches (none currently, since dxp-files keeps explorer.exe as the desktop host).
pub(crate) fn linked(_name: &str, _on: bool) -> Option<(&'static str, bool)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_touches_only_the_difference() {
        let inst = [true, true, false, false, true];
        let want = [true, false, true, false, false];
        let (rm, add) = plan(&[0, 1, 2, 3, 4], |i| inst[i], |i| want[i]);
        assert_eq!(rm, vec![4, 1]);
        assert_eq!(add, vec![2]);
    }

    #[test]
    fn fresh_install_selects_all_bulk_components() {
        assert!(selected_by_default("dxp-files", false));
        assert!(selected_by_default("dxp-wallpaper", false));
        assert!(selected_by_default("topbar", false));
        assert!(selected_by_default("rust-search", false));
    }

    #[test]
    fn express_installs_the_safe_set_and_keeps_what_is_there() {
        assert!(express_pick("topbar", true, false));
        assert!(express_pick("dxp-files", true, false));
        assert!(express_pick("dxp-wallpaper", true, false));
        assert!(!express_pick("purge", false, false) && !express_pick("debloat", false, false), "extras never by default");
        assert!(express_pick("debloat", false, true));
    }
}
