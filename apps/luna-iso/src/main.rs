//! `luna-iso` — kreator własnej dystrybucji Linux opartej na PaganOS.

use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    luna_iso::run()
}
