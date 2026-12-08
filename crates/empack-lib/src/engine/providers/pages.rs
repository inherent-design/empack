//! Browser destinations derived from verified provider selections, never from download locators.
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadPage(String);
impl DownloadPage {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn project_page(&self) -> &str {
        self.0
            .rsplit_once("/version/")
            .or_else(|| self.0.rsplit_once("/files/"))
            .map_or(self.as_str(), |(project, _)| project)
    }
}
impl ProviderCatalog {
    /// Resolve ownership of the exact selection before deriving its public download page.
    /// This is read-only network discovery; opening a browser needs separate host approval.
    pub async fn download_page(
        &self,
        scope: &mut WorkScope,
        pin: ResolvedPin,
        limits: CatalogLimits,
    ) -> Result<RetainedOutput<DownloadPage>> {
        self.resolve_exact(scope, pin, limits)
            .await?
            .map(|resolution| page(&resolution))
            .transpose()
    }
}
fn page(resolution: &ProviderResolution) -> Result<DownloadPage> {
    selection_page(&resolution.project, &resolution.pin)
}

/// Public display links from already admitted project/selection metadata; no network effect.
pub(super) fn selection_page(
    project: &CanonicalProject,
    pin: &ResolvedPin,
) -> Result<DownloadPage> {
    ensure!(project.id == pin.project, CatalogError::Identity);
    // These characters are safe both as a URL segment and as a Windows start argument.
    // Reject encoding, query syntax and shell syntax instead of passing it to an opener.
    ensure!(
        !project.slug.is_empty()
            && project.slug.len() <= 256
            && project.slug != "."
            && project.slug != ".."
            && project
                .slug
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.+".contains(&byte)),
        CatalogError::InvalidRecord
    );
    let kind = project.kinds.as_slice()[0];
    let url = match (&project.id, &pin.selection) {
        (ProviderProjectId::Modrinth(_), PinSelector::ModrinthVersion(version)) => {
            let kind = match kind {
                ContentKind::Mod => "mod",
                ContentKind::ResourcePack => "resourcepack",
                ContentKind::ShaderPack => "shader",
                ContentKind::DataPack => "datapack",
                _ => return Err(CatalogError::UnsupportedKind.into()),
            };
            format!(
                "https://modrinth.com/{kind}/{}/version/{version}",
                project.slug
            )
        }
        (ProviderProjectId::CurseForge(_), PinSelector::CurseForgeFile(file)) => {
            let kind = match kind {
                ContentKind::Mod => "mc-mods",
                ContentKind::ResourcePack => "texture-packs",
                ContentKind::ShaderPack => "shaders",
                ContentKind::DataPack => "data-packs",
                ContentKind::World => "worlds",
                _ => return Err(CatalogError::UnsupportedKind.into()),
            };
            format!(
                "https://www.curseforge.com/minecraft/{kind}/{}/files/{file}",
                project.slug
            )
        }
        _ => return Err(CatalogError::Identity.into()),
    };
    Ok(DownloadPage(url))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::providers::tests::{
        bytes, cf_file, cf_project, mr_project, mr_version, pin,
    };
    use empack_core::model::ProviderKind;
    #[test]
    fn browser_pages_keep_provider_kind_and_exact_selection() {
        let mut mr = super::super::modrinth::selection(
            super::super::modrinth::project(&bytes(&mr_project())).unwrap(),
            &pin(ProviderKind::Modrinth),
            &bytes(&mr_version()),
        )
        .unwrap();
        assert_eq!(
            page(&mr).unwrap().as_str(),
            "https://modrinth.com/mod/sodium/version/abcdefgh"
        );
        let mut cf = super::super::curseforge::selection(
            super::super::curseforge::project(&bytes(&cf_project()), false).unwrap(),
            &pin(ProviderKind::CurseForge),
            &bytes(&cf_file()),
        )
        .unwrap();
        assert_eq!(
            page(&cf).unwrap().as_str(),
            "https://www.curseforge.com/minecraft/mc-mods/sodium/files/456"
        );
        assert_eq!(
            page(&cf).unwrap().project_page(),
            "https://www.curseforge.com/minecraft/mc-mods/sodium"
        );
        for (kind, segment) in [
            (ContentKind::Mod, "mod"),
            (ContentKind::ResourcePack, "resourcepack"),
            (ContentKind::ShaderPack, "shader"),
            (ContentKind::DataPack, "datapack"),
        ] {
            mr.project.kinds = NonEmpty::new(vec![kind]).unwrap();
            assert_eq!(
                page(&mr).unwrap().as_str(),
                format!("https://modrinth.com/{segment}/sodium/version/abcdefgh")
            );
            assert_eq!(
                page(&mr).unwrap().project_page(),
                format!("https://modrinth.com/{segment}/sodium")
            );
        }
        mr.project.kinds = NonEmpty::new(vec![ContentKind::World]).unwrap();
        assert!(matches!(
            page(&mr).unwrap_err().downcast_ref::<CatalogError>(),
            Some(CatalogError::UnsupportedKind)
        ));
        mr.project.kinds = NonEmpty::new(vec![ContentKind::Mod]).unwrap();
        for (kind, segment) in [
            (ContentKind::Mod, "mc-mods"),
            (ContentKind::ResourcePack, "texture-packs"),
            (ContentKind::ShaderPack, "shaders"),
            (ContentKind::DataPack, "data-packs"),
            (ContentKind::World, "worlds"),
        ] {
            cf.project.kinds = NonEmpty::new(vec![kind]).unwrap();
            assert_eq!(
                page(&cf).unwrap().as_str(),
                format!("https://www.curseforge.com/minecraft/{segment}/sodium/files/456")
            );
        }
        let valid = mr.pin.clone();
        mr.pin.project = cf.project.id.clone();
        assert!(matches!(
            page(&mr).unwrap_err().downcast_ref::<CatalogError>(),
            Some(CatalogError::Identity)
        ));
        mr.pin = valid.clone();
        mr.pin.selection = cf.pin.selection.clone();
        assert!(matches!(
            page(&mr).unwrap_err().downcast_ref::<CatalogError>(),
            Some(CatalogError::Identity)
        ));
        mr.pin = valid;
        for slug in [
            "../other",
            "x%20y",
            "x&start",
            "x?token=secret",
            "x\nother",
            "x\\other",
            "x#fragment",
            "x=argument",
            "x\"quoted",
            "x space",
            ".",
            "",
        ] {
            mr.project.slug = slug.into();
            assert!(page(&mr).is_err(), "{slug:?}");
        }
    }
}
