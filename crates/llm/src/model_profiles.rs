use crate::{
    GenerationOptions, LlmError, ModelId, SamplingProfile, runtime::option_validation::validate_generation_options,
};
use serde::Deserialize;
use serde_saphyr::from_str as from_yaml_str;
use std::{collections::BTreeSet, sync::OnceLock};

include!(concat!(env!("OUT_DIR"), "/builtin_model_profiles.rs"));

static BUILTIN_CATALOG: OnceLock<Result<ModelProfileCatalog, LlmError>> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelThinkingMode {
    Auto,
    Boolean,
    Granular,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SamplingParameters {
    pub temperature: Option<f32>,
    #[serde(rename = "top_p")]
    pub diversity_threshold: Option<f32>,
    #[serde(rename = "top_k")]
    pub max_token_choices: Option<u32>,
    #[serde(rename = "min_p")]
    pub min_probability: Option<f32>,
    pub repeat_penalty: Option<f32>,
    pub presence_penalty: Option<f32>,
}

impl SamplingParameters {
    fn validate(&self) -> Result<(), LlmError> {
        validate_generation_options(&GenerationOptions {
            temperature: self.temperature,
            diversity_threshold: self.diversity_threshold,
            max_token_choices: self.max_token_choices,
            min_probability: self.min_probability,
            repeat_penalty: self.repeat_penalty,
            presence_penalty: self.presence_penalty,
            ..GenerationOptions::default()
        })
    }

    fn overlay(&mut self, generation: &GenerationOptions) {
        self.temperature = generation.temperature.or(self.temperature);
        self.diversity_threshold = generation.diversity_threshold.or(self.diversity_threshold);
        self.max_token_choices = generation.max_token_choices.or(self.max_token_choices);
        self.min_probability = generation.min_probability.or(self.min_probability);
        self.repeat_penalty = generation.repeat_penalty.or(self.repeat_penalty);
        self.presence_penalty = generation.presence_penalty.or(self.presence_penalty);
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ThinkingRecipes {
    default: Option<SamplingParameters>,
    thinking_on: Option<SamplingParameters>,
    thinking_off: Option<SamplingParameters>,
}

impl ThinkingRecipes {
    fn select(&self, thinking_enabled: bool) -> Option<&SamplingParameters> {
        if thinking_enabled {
            self.thinking_on.as_ref()
        } else {
            self.thinking_off.as_ref()
        }
        .or(self.default.as_ref())
    }

    fn validate(&self) -> Result<(), LlmError> {
        if self.select(true).is_none() || self.select(false).is_none() {
            return Err(LlmError::InvalidRequest(
                "sampling recipe must cover both thinking modes".into(),
            ));
        }

        for parameters in [&self.default, &self.thinking_on, &self.thinking_off]
            .into_iter()
            .flatten()
        {
            parameters.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SamplingRecipes {
    precise: ThinkingRecipes,
    balanced: ThinkingRecipes,
    creative: ThinkingRecipes,
}

impl SamplingRecipes {
    fn select(&self, profile: SamplingProfile) -> Option<&ThinkingRecipes> {
        match profile {
            SamplingProfile::Auto => None,
            SamplingProfile::Precise => Some(&self.precise),
            SamplingProfile::Balanced => Some(&self.balanced),
            SamplingProfile::Creative => Some(&self.creative),
        }
    }

    fn validate(&self) -> Result<(), LlmError> {
        for recipe in [&self.precise, &self.balanced, &self.creative] {
            recipe.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FamilyProfile {
    family: String,
    priority: i32,
    match_prefixes: Vec<String>,
    thinking: ModelThinkingMode,
    #[serde(default)]
    omit_thinking_history_for_tags: Vec<String>,
    profiles: SamplingRecipes,
}

#[derive(Debug)]
pub struct ModelProfileCatalog {
    families: Vec<FamilyProfile>,
    default: FamilyProfile,
}

impl ModelProfileCatalog {
    pub fn built_in() -> Result<&'static Self, LlmError> {
        BUILTIN_CATALOG
            .get_or_init(|| Self::from_yaml(BUILTIN_MODEL_PROFILE_YAML))
            .as_ref()
            .map_err(Clone::clone)
    }

    pub fn from_yaml(entries: &[(&str, &str)]) -> Result<Self, LlmError> {
        let mut families = Vec::new();
        let mut default = None;
        let mut family_names = BTreeSet::new();
        let mut matching_rules = BTreeSet::new();

        for (name, yaml) in entries {
            let mut profile: FamilyProfile = from_yaml_str(yaml)
                .map_err(|error| LlmError::InvalidRequest(format!("invalid model profile {name}: {error}")))?;
            profile.family = profile.family.trim().to_ascii_lowercase();

            if profile.family.is_empty() || !family_names.insert(profile.family.clone()) {
                return Err(LlmError::InvalidRequest(format!(
                    "empty or duplicate model family in {name}: {}",
                    profile.family
                )));
            }

            profile
                .profiles
                .validate()
                .map_err(|error| LlmError::InvalidRequest(format!("invalid sampling values in {name}: {error}")))?;

            for tag in &mut profile.omit_thinking_history_for_tags {
                *tag = tag.trim().to_ascii_lowercase();

                if tag.is_empty() {
                    return Err(LlmError::InvalidRequest(format!(
                        "empty thinking history tag in {name}"
                    )));
                }
            }

            if profile.family == "default" {
                if !profile.match_prefixes.is_empty() {
                    return Err(LlmError::InvalidRequest(format!(
                        "default model profile {name} must have no match prefixes"
                    )));
                }

                default = Some(profile);
                continue;
            }

            if profile.match_prefixes.is_empty() {
                return Err(LlmError::InvalidRequest(format!(
                    "model profile {name} must specify match prefixes"
                )));
            }

            for prefix in &mut profile.match_prefixes {
                *prefix = prefix.trim().to_ascii_lowercase();
                if prefix.is_empty() || !matching_rules.insert((profile.priority, prefix.clone())) {
                    return Err(LlmError::InvalidRequest(format!(
                        "empty or ambiguous model profile prefix in {name}: {prefix}"
                    )));
                }
            }

            families.push(profile);
        }

        let default =
            default.ok_or_else(|| LlmError::InvalidRequest("model profile catalog requires a default family".into()))?;
        families.sort_by(|left, right| {
            right
                .priority
                .cmp(&left.priority)
                .then_with(|| left.family.cmp(&right.family))
        });

        Ok(Self { families, default })
    }

    pub fn resolve(
        &self,
        model_id: &ModelId,
        thinking_enabled: bool,
        generation: &GenerationOptions,
    ) -> SamplingParameters {
        let mut parameters = if generation.profile == SamplingProfile::Auto {
            SamplingParameters::default()
        } else {
            self.family_for(model_id)
                .profiles
                .select(generation.profile)
                .and_then(|recipe| recipe.select(thinking_enabled))
                .cloned()
                .unwrap_or_default()
        };
        parameters.overlay(generation);
        parameters
    }

    pub fn thinking_mode(&self, model_id: &ModelId) -> ModelThinkingMode {
        self.family_for(model_id).thinking
    }

    pub fn omit_thinking_history(&self, model_id: &ModelId) -> bool {
        let name = model_id.as_str().rsplit(['/', '\\']).next().unwrap_or_default();

        let Some((_, tag)) = name.split_once(':') else {
            return false;
        };

        let tag = tag.to_ascii_lowercase();

        self.family_for(model_id)
            .omit_thinking_history_for_tags
            .iter()
            .any(|prefix| tag.starts_with(prefix.as_str()))
    }

    fn family_for(&self, model_id: &ModelId) -> &FamilyProfile {
        let model = model_id.as_str().to_ascii_lowercase();
        let name = model.rsplit(['/', '\\']).next().unwrap_or(&model);

        self.families
            .iter()
            .filter_map(|family| {
                family
                    .match_prefixes
                    .iter()
                    .filter(|prefix| model.starts_with(prefix.as_str()) || name.starts_with(prefix.as_str()))
                    .map(String::len)
                    .max()
                    .map(|length| (family, length))
            })
            .max_by(|(left, left_length), (right, right_length)| {
                left.priority
                    .cmp(&right.priority)
                    .then_with(|| left_length.cmp(right_length))
                    .then_with(|| right.family.cmp(&left.family))
            })
            .map(|(family, _)| family)
            .unwrap_or(&self.default)
    }
}
