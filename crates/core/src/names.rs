//! What people and households can be called: which characters a name may have, and
//! where.

/// A name stands in other people's screens, so it must show as something, on one
/// line, and leave the text around it alone. That two names look alike is for the
/// screens to show.
///
/// This is part of format 1. A device that refused a name which another one took would
/// show someone without a name, and one that takes more would write what others refuse:
/// so it changes only with a new number for the part. A newer Unicode changes nothing
/// here, as the characters are listed below. Only `is_whitespace` and `is_control` come
/// with the compiler, and Unicode has promised to keep the second.
pub(crate) fn can_be_a_name(name: &str) -> bool {
    shows_well(name, 50)
}

/// The same for the name of a browser and system, which stands in a list too. It is
/// sent and stored, but nobody signs it: this may change.
pub(crate) fn can_name_a_device(name: &str) -> bool {
    shows_well(name, 60)
}

fn shows_well(name: &str, most: usize) -> bool {
    let end = name.trim_end_matches(picks_a_shape);
    // The name as it is seen.
    let seen: Vec<char> = name.chars().filter(|c| !joins_or_shapes(*c)).collect();
    (1..=most).contains(&name.chars().count())
        && !name.contains(misleads)
        && !name.starts_with(|first| joins_or_shapes(first) || is_a_mark(first))
        && !name.starts_with(char::is_whitespace)
        && !end.ends_with(|last: char| joins(last) || last.is_whitespace())
        && !seen
            .windows(2)
            .any(|two| two.iter().all(|c| c.is_whitespace()))
        && !seen
            .windows(MOST_MARKS + 1)
            .any(|run| run.iter().all(|c| is_a_mark(*c)))
}

/// The most marks that a letter carries. More of them make towers that cover the
/// lines around the name.
const MOST_MARKS: usize = 4;

/// Marks that stand on the letter before them, in the ranges that many scripts
/// share.
fn is_a_mark(character: char) -> bool {
    matches!(
        character,
        '\u{300}'..='\u{36f}'
            | '\u{1ab0}'..='\u{1aff}'
            | '\u{1dc0}'..='\u{1dff}'
            | '\u{20d0}'..='\u{20ff}'
            | '\u{fe20}'..='\u{fe2f}'
    )
}

/// What nobody sees, but emoji and some scripts need between or after other
/// characters.
pub(crate) fn joins_or_shapes(character: char) -> bool {
    joins(character) || picks_a_shape(character)
}

/// Keeps two characters apart, as Persian does inside some names, or joins them.
fn joins(character: char) -> bool {
    matches!(character, '\u{200c}' | '\u{200d}')
}

/// Picks the shape of the character before it.
fn picks_a_shape(character: char) -> bool {
    matches!(
        character,
        '\u{fe00}'..='\u{fe0f}'
            | '\u{e0100}'..='\u{e01ef}'
            // For Mongolian.
            | '\u{180b}'..='\u{180d}'
            | '\u{180f}'
    )
}

/// Characters that end the line, turn the direction of the text around them, that
/// nobody sees, or that stand for nothing. Besides control characters, these are
/// the ones that Unicode calls "default ignorable", without those of
/// `joins_or_shapes`, and a few more: the ends of lines and paragraphs, the marks
/// of annotations, what stands for an object, the empty Braille cell and note
/// head, what arranges hieroglyphs, and the characters that Unicode leaves to
/// private use or to nobody.
pub(crate) fn misleads(character: char) -> bool {
    character.is_control()
        || u32::from(character) & 0xfffe == 0xfffe
        || !joins_or_shapes(character)
            && matches!(
                character,
                '\u{ad}'
                    | '\u{34f}'
                    | '\u{61c}'
                    | '\u{115f}'..='\u{1160}'
                    | '\u{17b4}'..='\u{17b5}'
                    | '\u{180e}'
                    | '\u{200b}'..='\u{200f}'
                    | '\u{2028}'..='\u{202e}'
                    | '\u{2060}'..='\u{206f}'
                    | '\u{2800}'
                    | '\u{3164}'
                    | '\u{e000}'..='\u{f8ff}'
                    | '\u{fdd0}'..='\u{fdef}'
                    | '\u{feff}'
                    | '\u{ffa0}'
                    | '\u{fff0}'..='\u{fffc}'
                    | '\u{13430}'..='\u{1345f}'
                    | '\u{1bca0}'..='\u{1bca3}'
                    | '\u{1d159}'
                    | '\u{1d173}'..='\u{1d17a}'
                    | '\u{e0000}'..='\u{e0fff}'
                    | '\u{f0000}'..='\u{10ffff}'
            )
}
