//! Namespace contributions at the pinned SDK props position.

/// The namespaces an SDK adds as global usings when `ImplicitUsings` is
/// `enable` or `true`, from the pinned SDK props.
pub(crate) static IMPLICIT_USINGS: &[(&str, &[&str])] = &[
    ("Microsoft.NET.Sdk", BASE_USINGS),
    ("Microsoft.NET.Sdk.Web", WEB_USINGS),
    ("Microsoft.NET.Sdk.Worker", WORKER_USINGS),
];

const BASE_USINGS: &[&str] = &[
    "System",
    "System.Collections.Generic",
    "System.IO",
    "System.Linq",
    "System.Net.Http",
    "System.Threading",
    "System.Threading.Tasks",
];

const WEB_USINGS: &[&str] = &[
    "System",
    "System.Collections.Generic",
    "System.IO",
    "System.Linq",
    "System.Net.Http",
    "System.Net.Http.Json",
    "System.Threading",
    "System.Threading.Tasks",
    "Microsoft.AspNetCore.Builder",
    "Microsoft.AspNetCore.Hosting",
    "Microsoft.AspNetCore.Http",
    "Microsoft.AspNetCore.Routing",
    "Microsoft.Extensions.Configuration",
    "Microsoft.Extensions.DependencyInjection",
    "Microsoft.Extensions.Hosting",
    "Microsoft.Extensions.Logging",
];

const WORKER_USINGS: &[&str] = &[
    "System",
    "System.Collections.Generic",
    "System.IO",
    "System.Linq",
    "System.Net.Http",
    "System.Threading",
    "System.Threading.Tasks",
    "Microsoft.Extensions.Configuration",
    "Microsoft.Extensions.DependencyInjection",
    "Microsoft.Extensions.Hosting",
    "Microsoft.Extensions.Logging",
];

pub(super) fn supported(name: &str) -> bool {
    IMPLICIT_USINGS.iter().any(|(sdk, _)| *sdk == name)
}

impl<I: super::Inputs> super::Evaluator<'_, I> {
    pub(super) fn infer_framework(&mut self) {
        let identifier = self.sdk_property("TargetFrameworkIdentifier");
        let version = self.sdk_property("TargetFrameworkVersion");
        let inferred = match (identifier, version) {
            (Some(identifier), Some(version)) if !identifier.is_empty() && !version.is_empty() => {
                Some((identifier, version))
            }
            (Some(_), Some(_)) => self
                .properties
                .get("TargetFramework")
                .and_then(|tfm| framework(&tfm)),
            _ => None,
        };
        let (identifier, version) = match inferred {
            Some((identifier, version)) => (Some(identifier), Some(version)),
            None => (None, None),
        };
        self.properties
            .assign("TargetFrameworkIdentifier", identifier);
        self.properties.assign(
            "_TargetFrameworkVersionWithoutV",
            version.as_ref().map(|v| v.trim_start_matches('v').into()),
        );
        self.properties.assign("TargetFrameworkVersion", version);
    }

    fn sdk_property(&self, name: &str) -> Option<String> {
        if self.properties.was_assigned(name) {
            self.properties.get(name)
        } else {
            Some(String::new())
        }
    }
}

fn framework(tfm: &str) -> Option<(String, String)> {
    let tfm = tfm.to_ascii_lowercase();
    let (identifier, version) = if let Some(version) = tfm.strip_prefix("netstandard") {
        (".NETStandard", version.to_string())
    } else if let Some(version) = tfm.strip_prefix("netcoreapp") {
        (".NETCoreApp", version.to_string())
    } else {
        let version = tfm.strip_prefix("net")?;
        let version = version.split('-').next()?;
        if version.contains('.') {
            let major: u32 = version.split('.').next()?.parse().ok()?;
            if major < 5 {
                return None;
            }
            (".NETCoreApp", version.to_string())
        } else {
            if version.len() < 2 || version.len() > 3 || !version.starts_with(['1', '2', '3', '4'])
            {
                return None;
            }
            (
                ".NETFramework",
                version
                    .chars()
                    .map(|c| c.to_string())
                    .collect::<Vec<_>>()
                    .join("."),
            )
        }
    };
    if !version
        .split('.')
        .all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    Some((identifier.into(), format!("v{version}")))
}
