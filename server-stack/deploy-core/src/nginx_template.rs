//! Placeholder substitution for custom `pirate-nginx-snippet.conf` templates and project env files.

use std::path::Path;

/// Replace release path placeholders in deploy templates and env files.
///
/// Supports angle-bracket and shell-style forms:
/// `<PATH_PROJECT>` / `${PATH_PROJECT}`, `<VERSION>` / `${VERSION}`,
/// `<RELEASE_ROOT>` / `${RELEASE_ROOT}`, `<DOMAIN>` / `${DOMAIN}`.
pub fn substitute_release_placeholders(
    content: &str,
    project_root: &Path,
    version: &str,
    domain: Option<&str>,
) -> String {
    let project = project_root.to_string_lossy();
    let release_root = format!("{}/releases/{}", project, version);
    let mut out = content
        .replace("<PATH_PROJECT>", &project)
        .replace("${PATH_PROJECT}", &project)
        .replace("<VERSION>", version)
        .replace("${VERSION}", version)
        .replace("<RELEASE_ROOT>", &release_root)
        .replace("${RELEASE_ROOT}", &release_root);
    if let Some(d) = domain {
        let d = d.trim();
        if !d.is_empty() {
            out = out.replace("<DOMAIN>", d).replace("${DOMAIN}", d);
        }
    }
    out
}

/// Replace `<PATH_PROJECT>`, `<VERSION>`, `<RELEASE_ROOT>`, and optionally `<DOMAIN>` in a nginx template.
pub fn substitute_nginx_template(
    content: &str,
    project_root: &Path,
    version: &str,
    domain: Option<&str>,
) -> String {
    substitute_release_placeholders(content, project_root, version, domain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn substitutes_all_placeholders() {
        let root = PathBuf::from("/var/lib/pirate/deploy/projects/p-test");
        let out = substitute_nginx_template(
            "root <PATH_PROJECT>/releases/<VERSION>/dist;\n# <RELEASE_ROOT>",
            &root,
            "0.1.1",
            None,
        );
        assert!(out.contains("root /var/lib/pirate/deploy/projects/p-test/releases/0.1.1/dist;"));
        assert!(out.contains("# /var/lib/pirate/deploy/projects/p-test/releases/0.1.1"));
        assert!(!out.contains("<PATH_PROJECT>"));
        assert!(!out.contains("<VERSION>"));
        assert!(!out.contains("<RELEASE_ROOT>"));
    }

    #[test]
    fn substitutes_shell_style_placeholders() {
        let root = PathBuf::from("/var/lib/pirate/deploy/projects/p-mail");
        let out = substitute_release_placeholders(
            "STAGE=${PATH_PROJECT}/releases/${VERSION}/.release/\nROOT=${RELEASE_ROOT}",
            &root,
            "0.2.1",
            None,
        );
        assert!(out.contains(
            "STAGE=/var/lib/pirate/deploy/projects/p-mail/releases/0.2.1/.release/"
        ));
        assert!(out.contains(
            "ROOT=/var/lib/pirate/deploy/projects/p-mail/releases/0.2.1"
        ));
        assert!(!out.contains("${PATH_PROJECT}"));
        assert!(!out.contains("${VERSION}"));
    }

    #[test]
    fn substitutes_domain_placeholder() {
        let root = PathBuf::from("/var/lib/pirate/deploy/projects/p-test");
        let out = substitute_nginx_template(
            "server_name <DOMAIN>;\nserver_name a<DOMAIN>;",
            &root,
            "0.1.0",
            Some("auth.example.com"),
        );
        assert!(out.contains("server_name auth.example.com;"));
        assert!(out.contains("server_name aauth.example.com;"));
        assert!(!out.contains("<DOMAIN>"));
    }

    #[test]
    fn authservice_nginx_template_substitution() {
        let root = PathBuf::from("/var/lib/pirate/deploy/projects/p-auth");
        let template = r#"
server_name <DOMAIN>;
server_name a<DOMAIN>;
ssl_certificate /etc/letsencrypt/live/a<DOMAIN>/fullchain.pem;
root <RELEASE_ROOT>/.release/frontend;
"#;
        let out = substitute_nginx_template(
            template,
            &root,
            "0.1.0",
            Some("auth.ai-spbholding.ru"),
        );
        assert!(out.contains("server_name auth.ai-spbholding.ru;"));
        assert!(out.contains("server_name aauth.ai-spbholding.ru;"));
        assert!(out.contains("/etc/letsencrypt/live/aauth.ai-spbholding.ru/fullchain.pem;"));
        assert!(out.contains(
            "root /var/lib/pirate/deploy/projects/p-auth/releases/0.1.0/.release/frontend;"
        ));
        assert!(!out.contains("<DOMAIN>"));
        assert!(!out.contains("<RELEASE_ROOT>"));
    }

    #[test]
    fn leaves_domain_placeholder_when_unset() {
        let root = PathBuf::from("/var/lib/pirate/deploy/projects/p-test");
        let out = substitute_nginx_template(
            "server_name <DOMAIN>;",
            &root,
            "0.1.0",
            None,
        );
        assert!(out.contains("server_name <DOMAIN>;"));
    }
}
