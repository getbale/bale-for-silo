//! The back bar's slot (ui-components B.4 Back bar, behavior-spec TB-9): the top bar's view (`topbar::BarView`) with
//! the wordmark, an optional tagline and one anchored Back tab, in a slot of its own, so that a pushed or sign-in
//! page's bar and the shell's bar can both be open. One per thread; a newer one ends the older.

use super::topbar::BarView;

super::slot::page_slot!(BarView);
