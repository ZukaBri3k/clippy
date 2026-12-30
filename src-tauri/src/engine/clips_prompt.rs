//! What to ask an LLM so that it answers with a list of clips to import.

const TEMPLATE: &str = include_str!("clips_prompt.txt");
const LINK_PLACE: &str = "[COLLE LE LIEN ICI]";

/// The prompt about the video at this link. Without a link, the prompt says where to put it.
pub fn clips_prompt(link: Option<&str>) -> String {
    match link.map(str::trim) {
        None | Some("") => TEMPLATE.to_owned(),
        Some(link) => TEMPLATE.replacen(LINK_PLACE, link, 1),
    }
}
