use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, RwLock, Weak},
};

use kube::config::Kubeconfig;
use rhai::exported_module;
use serde::Serialize;

use crate::scripting::{
    modules,
    scripts_provider::{ScriptType, ScriptsProvider},
    types::{
        commons::ContentScript,
        form_widgets::{register_form_widgets, FormValidationError, FormValues, FormWidget},
        kubeconfig_providers::KubeconfigProvider,
    },
};

/// Upper bound for the number of operations a single provider closure call may perform.
/// Provider closures are pure and run during startup, so a runaway script must not hang the app.
const MAX_OPERATIONS: u64 = 1_000_000;

struct RegisteredProvider {
    definition: KubeconfigProvider,
    ast: Arc<rhai::AST>,
}

/// What the frontend needs to know about a provider to render its form.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ProviderDescriptor {
    pub name: String,
    pub form: Vec<FormWidget>,
}

/// The validated result of running a provider.
#[derive(Clone, Debug)]
pub struct ProviderOutput {
    pub kubeconfig: Kubeconfig,
    /// The kubeconfig's current-context, guaranteed to exist in `kubeconfig`
    pub context: String,
    /// Display name as returned by the provider's `title` closure, if any
    pub title: Option<String>,
}

/// App-wide scripting engine for `kubeconfig-providers` scripts.
///
/// Unlike the menu and presentation facades, this one does not belong to a cluster: providers
/// are needed before any cluster exists. Provider closures are pure — the engine only offers
/// form widgets and the `base64` module.
pub struct KubeconfigProviderFacade {
    engine: rhai::Engine,
    scripts: RwLock<HashMap<PathBuf, ContentScript>>,
    providers: RwLock<Vec<RegisteredProvider>>,
}

impl KubeconfigProviderFacade {
    pub fn new() -> Arc<Self> {
        Arc::new_cyclic(|weak| Self {
            engine: Self::make_engine(weak.clone()),
            scripts: RwLock::new(HashMap::new()),
            providers: RwLock::new(Vec::new()),
        })
    }

    fn make_engine(facade: Weak<Self>) -> rhai::Engine {
        let mut engine = rhai::Engine::new();

        register_form_widgets(&mut engine);
        engine.build_type::<KubeconfigProvider>();
        engine.register_static_module("base64", exported_module!(modules::base64_rhai).into());

        engine.register_fn(
            "register_kubeconfig_provider",
            move |ctx: rhai::NativeCallContext,
                  definition: KubeconfigProvider|
                  -> Result<(), Box<rhai::EvalAltResult>> {
                let facade = facade.upgrade().expect("facade dropped");
                let script = ctx
                    .call_source()
                    .ok_or("only file-based scripts supported")?;

                facade
                    .register_provider(definition, script)
                    .map_err(|e| e.to_string().into())
            },
        );

        engine.set_max_expr_depths(64, 32);
        engine.set_max_operations(MAX_OPERATIONS);

        engine
    }

    fn register_provider(
        &self,
        definition: KubeconfigProvider,
        script: &str,
    ) -> Result<(), KubeconfigProviderError> {
        let ast = self
            .scripts
            .read()
            .unwrap()
            .get(Path::new(script))
            .and_then(|s| s.ast.as_ref())
            .ok_or(KubeconfigProviderError::PendingCompilation)?
            .as_ref()
            .map_err(|_| KubeconfigProviderError::CompilationError)?
            .clone();

        let mut providers = self.providers.write().unwrap();

        if providers
            .iter()
            .any(|p| p.definition.name == definition.name)
        {
            tracing::warn!(
                "Ignoring kubeconfig provider '{}' from {script}: a provider with that name is already registered",
                definition.name
            );
            return Ok(());
        }

        providers.push(RegisteredProvider { definition, ast });

        Ok(())
    }

    /// Compiles and evaluates all kubeconfig provider scripts. A broken script is logged and
    /// skipped so it cannot take down the other providers.
    pub fn evaluate(&self, scripts_provider: &ScriptsProvider) {
        let entrypoints =
            match scripts_provider.get_scripts_for_type(ScriptType::KubeconfigProvider) {
                Ok(entrypoints) => entrypoints,
                Err(e) => {
                    tracing::error!("Failed to list kubeconfig provider scripts: {e}");
                    return;
                }
            };

        for entrypoint in entrypoints {
            tracing::info!("Evaluating {}", entrypoint.to_string_lossy());
            let ast = self.engine.compile_file(entrypoint.clone());
            self.evaluate_compiled(entrypoint, ast);
        }
    }

    fn evaluate_compiled(
        &self,
        entrypoint: PathBuf,
        ast: Result<rhai::AST, Box<rhai::EvalAltResult>>,
    ) {
        let ast = ast.map(Arc::new);
        let evaluable = ast.as_ref().ok().cloned();

        if let Err(e) = &ast {
            tracing::error!("Failed to compile {}: {e}", entrypoint.to_string_lossy());
        }

        self.scripts
            .write()
            .unwrap()
            .entry(entrypoint.clone())
            .or_insert_with(ContentScript::new)
            .ast = Some(ast);

        if let Some(ast) = evaluable {
            if let Err(e) = self.engine.eval_ast::<()>(&ast) {
                tracing::error!("Failed to evaluate {}: {e}", entrypoint.to_string_lossy());
            }
        }
    }

    /// Name of the cluster list that clusters of the given provider are shown in. Falls back
    /// to the provider name, also for providers that are no longer installed.
    pub fn section_for(&self, provider: &str) -> String {
        self.providers
            .read()
            .unwrap()
            .iter()
            .find(|p| p.definition.name == provider)
            .and_then(|p| p.definition.section.clone())
            .unwrap_or_else(|| provider.to_owned())
    }

    pub fn list_providers(&self) -> Vec<ProviderDescriptor> {
        self.providers
            .read()
            .unwrap()
            .iter()
            .map(|p| ProviderDescriptor {
                name: p.definition.name.clone(),
                form: p.definition.form.clone(),
            })
            .collect()
    }

    /// Runs the named provider with the given form values and validates its output.
    ///
    /// Blocks for as long as the script runs; call from a blocking context.
    pub fn run(
        &self,
        provider: &str,
        values: &FormValues,
    ) -> Result<ProviderOutput, KubeconfigProviderError> {
        let (definition, ast) = {
            let providers = self.providers.read().unwrap();
            let registered = providers
                .iter()
                .find(|p| p.definition.name == provider)
                .ok_or_else(|| KubeconfigProviderError::NoSuchProvider(provider.to_owned()))?;

            (registered.definition.clone(), Arc::clone(&registered.ast))
        };

        values.validate(&definition.form)?;
        let values = values
            .to_rhai_map(&definition.form)
            .map_err(KubeconfigProviderError::Build)?;

        let kubeconfig_yaml = definition
            .build
            .call::<rhai::Dynamic>(&self.engine, &ast, (values.clone(),))
            .map_err(KubeconfigProviderError::Build)?
            .into_string()
            .map_err(|actual| KubeconfigProviderError::BuildReturnType(actual.to_owned()))?;

        let kubeconfig = Kubeconfig::from_yaml(&kubeconfig_yaml)
            .map_err(|e| KubeconfigProviderError::InvalidKubeconfig(e.to_string()))?;

        let context = kubeconfig
            .current_context
            .clone()
            .filter(|c| !c.is_empty())
            .ok_or(KubeconfigProviderError::MissingCurrentContext)?;

        if !kubeconfig.contexts.iter().any(|c| c.name == context) {
            return Err(KubeconfigProviderError::UnknownCurrentContext(context));
        }

        let title = definition
            .title
            .map(|title| {
                let title = title
                    .call::<rhai::Dynamic>(&self.engine, &ast, (values,))
                    .map_err(KubeconfigProviderError::Title)?;

                if title.is_unit() {
                    return Ok(None);
                }

                title
                    .into_string()
                    .map(|t| Some(t.trim().to_owned()).filter(|t| !t.is_empty()))
                    .map_err(|actual| KubeconfigProviderError::TitleReturnType(actual.to_owned()))
            })
            .transpose()?
            .flatten();

        Ok(ProviderOutput {
            kubeconfig,
            context,
            title,
        })
    }
}

#[derive(thiserror::Error, Debug)]
pub enum KubeconfigProviderError {
    #[error("No kubeconfig provider named '{0}' is installed")]
    NoSuchProvider(String),

    #[error(transparent)]
    InvalidValues(#[from] FormValidationError),

    #[error("The provider failed to build a kubeconfig: {0}")]
    Build(Box<rhai::EvalAltResult>),

    #[error("The provider must return the kubeconfig as a string, but returned {0}")]
    BuildReturnType(String),

    #[error("The provider returned an invalid kubeconfig: {0}")]
    InvalidKubeconfig(String),

    #[error("The kubeconfig has no current-context")]
    MissingCurrentContext,

    #[error("The kubeconfig's current-context '{0}' does not exist in its contexts")]
    UnknownCurrentContext(String),

    #[error("The provider failed to build a title: {0}")]
    Title(Box<rhai::EvalAltResult>),

    #[error("The provider's title must be a string or (), but was {0}")]
    TitleReturnType(String),

    #[error("The script has not yet been compiled")]
    PendingCompilation,

    #[error("The script has a compilation error")]
    CompilationError,
}

#[cfg(test)]
mod tests {
    use super::*;

    const KUBECONFIG: &str = r#"
apiVersion: v1
kind: Config
current-context: dev
clusters:
  - name: dev
    cluster:
      server: https://127.0.0.1:6443
contexts:
  - name: dev
    context:
      cluster: dev
      user: dev
users:
  - name: dev
    user:
      token: abc
"#;

    fn facade_with(source: &str) -> Arc<KubeconfigProviderFacade> {
        let facade = KubeconfigProviderFacade::new();
        let name = "test-provider.rhai";
        let ast = facade
            .engine
            .compile(source)
            .map(|mut ast| {
                ast.set_source(name);
                ast
            })
            .map_err(Into::into);

        facade.evaluate_compiled(name.into(), ast);
        facade
    }

    fn paste_values(kubeconfig: &str) -> FormValues {
        FormValues::from_iter([("kubeconfig", kubeconfig)])
    }

    const PASTE_PROVIDER: &str = r#"
        register_kubeconfig_provider(KubeconfigProvider(#{
            name: "Paste",
            form: [
                TextInput(#{ key: "name", label: "Name", required: false }),
                TextArea(#{ key: "kubeconfig", label: "Kubeconfig" }),
            ],
            title: |values| if values.name == "" { () } else { values.name },
            build: |values| values.kubeconfig
        }));
    "#;

    #[test]
    fn test_registers_and_lists_providers() {
        let facade = facade_with(PASTE_PROVIDER);
        let providers = facade.list_providers();

        assert_eq!(1, providers.len());
        assert_eq!("Paste", providers[0].name);
        assert_eq!(2, providers[0].form.len());
    }

    #[test]
    fn test_section_falls_back_to_provider_name() {
        let facade = facade_with(PASTE_PROVIDER);

        assert_eq!("Paste", facade.section_for("Paste"));
        assert_eq!("Uninstalled", facade.section_for("Uninstalled"));
    }

    #[test]
    fn test_ignores_duplicate_provider_names() {
        let facade = facade_with(&format!("{PASTE_PROVIDER}\n{PASTE_PROVIDER}"));

        assert_eq!(1, facade.list_providers().len());
    }

    #[test]
    fn test_run_returns_validated_kubeconfig() {
        let facade = facade_with(PASTE_PROVIDER);
        let output = facade.run("Paste", &paste_values(KUBECONFIG)).unwrap();

        assert_eq!("dev", output.context);
        assert_eq!(None, output.title);
    }

    #[test]
    fn test_run_uses_title_closure() {
        let facade = facade_with(PASTE_PROVIDER);
        let values = FormValues::from_iter([("kubeconfig", KUBECONFIG), ("name", "My cluster")]);

        let output = facade.run("Paste", &values).unwrap();

        assert_eq!(Some("My cluster"), output.title.as_deref());
    }

    #[test]
    fn test_run_rejects_invalid_values() {
        let facade = facade_with(PASTE_PROVIDER);

        assert!(matches!(
            facade.run("Paste", &FormValues::default()),
            Err(KubeconfigProviderError::InvalidValues(_))
        ));
        assert!(matches!(
            facade.run("Nope", &paste_values(KUBECONFIG)),
            Err(KubeconfigProviderError::NoSuchProvider(_))
        ));
    }

    #[test]
    fn test_run_rejects_invalid_kubeconfigs() {
        let facade = facade_with(PASTE_PROVIDER);

        assert!(matches!(
            facade.run("Paste", &paste_values("{ not: [valid")),
            Err(KubeconfigProviderError::InvalidKubeconfig(_))
        ));
        assert!(matches!(
            facade.run(
                "Paste",
                &paste_values(&KUBECONFIG.replace("current-context: dev", ""))
            ),
            Err(KubeconfigProviderError::MissingCurrentContext)
        ));
        assert!(matches!(
            facade.run(
                "Paste",
                &paste_values(&KUBECONFIG.replace("current-context: dev", "current-context: prod"))
            ),
            Err(KubeconfigProviderError::UnknownCurrentContext(_))
        ));
    }

    #[test]
    fn test_run_reports_script_errors() {
        let facade = facade_with(
            r#"
            register_kubeconfig_provider(KubeconfigProvider(#{
                name: "Throws",
                build: |values| throw "boom"
            }));
            register_kubeconfig_provider(KubeconfigProvider(#{
                name: "Number",
                build: |values| 42
            }));
            register_kubeconfig_provider(KubeconfigProvider(#{
                name: "Loops",
                build: |values| { loop {} }
            }));
            "#,
        );

        assert!(matches!(
            facade.run("Throws", &FormValues::default()),
            Err(KubeconfigProviderError::Build(_))
        ));
        assert!(matches!(
            facade.run("Number", &FormValues::default()),
            Err(KubeconfigProviderError::BuildReturnType(_))
        ));
        assert!(matches!(
            facade.run("Loops", &FormValues::default()),
            Err(KubeconfigProviderError::Build(_))
        ));
    }

    #[test]
    fn test_broken_script_does_not_register() {
        let facade = facade_with("register_kubeconfig_provider(KubeconfigProvider(#{ name: 1 }));");

        assert!(facade.list_providers().is_empty());
    }

    #[test]
    fn test_builtin_static_kubeconfigs_provider() {
        let facade = facade_with(include_str!(
            "../../scripts/core/kubeconfig-providers/000-static-kubeconfigs.rhai"
        ));

        assert_eq!("Static Kubeconfigs", facade.section_for("Paste kubeconfig"));

        let output = facade
            .run("Paste kubeconfig", &paste_values(KUBECONFIG))
            .unwrap();
        assert_eq!("dev", output.context);
        assert_eq!(None, output.title);

        let values = FormValues::from_iter([("kubeconfig", KUBECONFIG), ("name", "Mine")]);
        let output = facade.run("Paste kubeconfig", &values).unwrap();
        assert_eq!(Some("Mine"), output.title.as_deref());
    }
}
