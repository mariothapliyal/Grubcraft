//! Two shader texts from one file: the Standard tier's and the High and Ultra
//! tiers'.
//!
//! The looks of High and Ultra (the directional sky light, the mist banks,
//! GGX highlights, the film curve and the grade table, the weather veils)
//! live in `world.wgsl` and `post.wgsl` beside the code they replace. A
//! shader's text is the whole of what the GPU's compiler works on, so the
//! looks cannot be left in the Standard text behind a run-time switch: on
//! Windows, where every pipeline goes through FXC, they made the world shader
//! about a third slower to compile and the software GPU of the smoke run too
//! slow to finish (PR #469). Standard keeps the text it always had; High and
//! Ultra take the text with the looks in it, and have their own pipelines
//! (`looks.rs`), made when first wanted.
//!
//! A line that is only `//#if high` opens a part that only the High text has;
//! an optional `//#else` follows it with the part only the Standard text has;
//! `//#endif` closes it. Parts do not nest. The marker lines themselves are
//! left out of both texts.

/// The text of `source` for the High and Ultra tiers (`high`) or Standard,
/// with LF line ends (a Windows checkout may have CRLF).
pub(crate) fn select(source: &str, high: bool) -> String {
    #[derive(Clone, Copy, PartialEq)]
    enum In {
        Both,
        High,
        Standard,
    }
    let mut out = String::with_capacity(source.len());
    let mut part = In::Both;
    for line in source.lines() {
        match line.trim() {
            "//#if high" => {
                assert!(part == In::Both, "`//#if high` inside a part");
                part = In::High;
            }
            "//#else" => {
                assert!(part == In::High, "`//#else` outside a High part");
                part = In::Standard;
            }
            "//#endif" => {
                assert!(part != In::Both, "`//#endif` outside a part");
                part = In::Both;
            }
            _ => {
                if part == In::Both || (part == In::High) == high {
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
    }
    assert!(part == In::Both, "a part is never closed");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_text_keeps_its_own_parts() {
        let text = "a\n//#if high\nb\n//#else\nc\n//#endif\nd\n//#if high\ne\n//#endif\nf\n";
        assert_eq!(select(text, true), "a\nb\nd\ne\nf\n");
        assert_eq!(select(text, false), "a\nc\nd\nf\n");
    }

    #[test]
    fn crlf_text_comes_out_with_lf() {
        let text = "a\r\n//#if high\r\nb\r\n//#else\r\nc\r\n//#endif\r\n";
        assert_eq!(select(text, true), "a\nb\n");
        assert_eq!(select(text, false), "a\nc\n");
    }

    #[test]
    #[should_panic(expected = "never closed")]
    fn an_open_part_is_refused() {
        select("//#if high\na\n", true);
    }

    #[test]
    #[should_panic(expected = "inside a part")]
    fn nested_parts_are_refused() {
        select("//#if high\n//#if high\na\n//#endif\n//#endif\n", true);
    }

    #[test]
    #[should_panic(expected = "outside a High part")]
    fn an_else_without_a_part_is_refused() {
        select("//#else\na\n", true);
    }
}
