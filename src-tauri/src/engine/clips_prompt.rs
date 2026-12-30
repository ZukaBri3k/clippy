//! What to ask an LLM so that it answers with a list of clips to import.

use serde::Deserialize;

const TEMPLATE: &str = include_str!("clips_prompt.txt");
const LINK_PLACE: &str = "[COLLE LE LIEN ICI]";

/// Where the clips will be published.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Platform {
    TikTok,
    Instagram,
    YoutubeShorts,
}

impl Platform {
    const ALL: [Self; 3] = [Self::TikTok, Self::Instagram, Self::YoutubeShorts];

    fn name(self) -> &'static str {
        match self {
            Self::TikTok => "TikTok",
            Self::Instagram => "Instagram",
            Self::YoutubeShorts => "YouTube Shorts",
        }
    }

    /// How many hashtags a publication accepts.
    fn hashtags(self) -> usize {
        match self {
            Self::TikTok | Self::Instagram => 5,
            Self::YoutubeShorts => 15,
        }
    }
}

/// The platforms that accept as many hashtags share the same text to publish.
struct Publication {
    platforms: Vec<Platform>,
    hashtags: usize,
}

/// The prompt about the video at this link, for these platforms. Without a link, the prompt
/// says where to put it. Without any platform, it is for all of them.
pub fn clips_prompt(link: Option<&str>, platforms: &[Platform]) -> String {
    let chosen: Vec<_> = Platform::ALL
        .into_iter()
        .filter(|platform| platforms.is_empty() || platforms.contains(platform))
        .collect();
    let publications = publications(&chosen);
    let count = publications.iter().map(|text| text.hashtags).max();
    let count = count.unwrap_or_default();

    let limits = publications.iter().map(|text| {
        let which = if text.hashtags == count {
            format!("Les {count}")
        } else {
            format!("Les {} premiers", text.hashtags)
        };
        let names = names(&text.platforms);
        format!(
            "{which} servent pour {names} : {} au maximum par publication.",
            text.hashtags
        )
    });
    let blocks = publications.iter().map(|text| {
        let hashtags = if text.hashtags == count {
            format!("les {count} hashtags")
        } else {
            format!("les {} premiers hashtags", text.hashtags)
        };
        format!(
            "- À publier sur {} : un bloc de code de texte séparé, propre à ce clip, avec le \
             titre sur la première ligne, la description sur la deuxième et {hashtags} sur la \
             troisième. N'y écris pas les mots « Titre », « Description » ou « Hashtags », pour \
             que je puisse le copier tel quel.",
            names(&text.platforms)
        )
    });
    let check = publications.iter().map(|text| {
        format!(
            "son bloc à publier pour {} avec {} hashtags",
            names(&text.platforms),
            text.hashtags
        )
    });

    let prompt = TEMPLATE
        .replace("{{platforms}}", &names(&chosen))
        .replace("{{count}}", &count.to_string())
        .replace("{{limits}}", &limits.collect::<Vec<_>>().join(" "))
        .replace("{{blocks}}", &blocks.collect::<Vec<_>>().join("\n"))
        .replace("{{check}}", &check.collect::<Vec<_>>().join(" et "));
    match link.map(str::trim) {
        None | Some("") => prompt,
        Some(link) => prompt.replacen(LINK_PLACE, link, 1),
    }
}

fn publications(platforms: &[Platform]) -> Vec<Publication> {
    let mut publications: Vec<Publication> = Vec::new();
    for &platform in platforms {
        let hashtags = platform.hashtags();
        match publications
            .iter_mut()
            .find(|text| text.hashtags == hashtags)
        {
            Some(same) => same.platforms.push(platform),
            None => publications.push(Publication {
                platforms: vec![platform],
                hashtags,
            }),
        }
    }
    publications
}

/// Such as « TikTok, Instagram et YouTube Shorts ».
fn names(platforms: &[Platform]) -> String {
    let names: Vec<_> = platforms.iter().map(|platform| platform.name()).collect();
    match names.split_last() {
        Some((last, others)) if !others.is_empty() => format!("{} et {last}", others.join(", ")),
        _ => names.concat(),
    }
}
