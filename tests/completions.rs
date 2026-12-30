#![cfg(feature = "test")]

mod common;
use common::*;

#[test]
fn completions_include_pacman_style_flag_subcommands() {
    test_dsl! { r##"
        in completions bash
        ou -Q
        ou --query
        ou -S
        ou --sync
    "## }
}
