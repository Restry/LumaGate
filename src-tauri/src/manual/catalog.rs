use crate::{database::Database, provider::Provider};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub const DOCUMENT_KEY: &str = "manual_gateway_v1";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    Anthropic,
    OpenaiChat,
    OpenaiResponses,
}

impl Protocol {
    pub fn format(&self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::OpenaiChat => "openai_chat",
            Self::OpenaiResponses => "openai_responses",
        }
    }
    pub fn endpoint(&self) -> &'static str {
        match self {
            Self::Anthropic => "messages",
            Self::OpenaiChat => "chat/completions",
            Self::OpenaiResponses => "responses",
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    #[serde(default)]
    pub protocol_override: Option<Protocol>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub max_output_tokens: Option<u64>,
    #[serde(default)]
    pub reasoning: Option<bool>,
    #[serde(default)]
    pub thinking_types: Option<Vec<String>>,
    #[serde(default)]
    pub reasoning_summaries: Option<bool>,
    #[serde(default)]
    pub reasoning_levels: Option<Vec<String>>,
    #[serde(default)]
    pub default_reasoning_level: Option<String>,
    #[serde(default)]
    pub input_modalities: Option<Vec<String>>,
    #[serde(default)]
    pub output_modalities: Option<Vec<String>>,
    #[serde(default)]
    pub supported_parameters: Option<Vec<String>>,
    #[serde(default)]
    pub metadata: Value,
    #[serde(default)]
    pub image: bool,
    #[serde(default)]
    pub tools: Option<bool>,
    #[serde(default)]
    pub context_window: Option<u64>,
    // Derived provenance: neither Provider data nor a saved document can assert a user rule.
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub limits_source: Option<super::limits::LimitSource>,
    #[serde(default = "yes")]
    pub enabled: bool,
}
fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    pub name: String,
    pub base_url: String,
    #[serde(default)]
    pub key_env: String,
    #[serde(default)]
    pub key_ref: Option<String>,
    /// Azure AD 应用注册租户 ID（Client Credentials）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub azure_tenant_id: Option<String>,
    /// Azure AD 应用注册客户端 ID；客户端密钥沿用 key_ref / key_env
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub azure_client_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copilot: Option<super::copilot::Binding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codex: Option<super::codex_sub::Binding>,
    pub protocol: Protocol,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default = "yes")]
    pub cost_estimation_enabled: bool,
    #[serde(default)]
    pub models: Vec<Model>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Balance {
    #[default]
    RoundRobin,
    Priority,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Policy {
    #[serde(default)]
    pub balance: Balance,
    #[serde(default = "yes")]
    pub failover: bool,
    #[serde(default)]
    pub fallbacks: Vec<String>,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            balance: Balance::RoundRobin,
            failover: true,
            fallbacks: vec![],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestResult {
    pub success: bool,
    pub latency_ms: u64,
    pub checked_at: String,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub revision: u64,
    pub providers: Vec<Source>,
    pub policies: BTreeMap<String, Policy>,
    pub tests: BTreeMap<String, TestResult>,
    #[serde(default)]
    pub blocked_models: BTreeSet<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub id: String,
    pub public_id: String,
    /// 展示名。名称歧义时 public_id 会退回稳定路由哈希，界面永不使用它做标题。
    pub display_name: String,
    /// 组内各来源自己的模型 ID。跨 copilot/ 命名空间合并后不止一个。
    pub model_ids: Vec<String>,
    pub model: Model,
    pub protocol: Protocol,
    pub protocol_mode: &'static str,
    pub automatic_protocol: Protocol,
    pub legacy_ids: Vec<String>,
    pub routing_error: Option<String>,
    pub blocked: bool,
    pub provider_ids: Vec<String>,
    pub provider_names: Vec<String>,
    pub policy: Policy,
}

pub fn test_key(group_id: &str, provider_id: &str) -> String {
    // 与前端 JSON.stringify([groupId, providerId]) 一致，不把来源结果混入旧的组测试。
    serde_json::to_string(&(group_id, provider_id)).expect("字符串对可序列化")
}

pub fn hash(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}
pub fn signature(protocol: &Protocol, model: &Model) -> String {
    let legacy = format!(
        "{}|{}|{:?}|{:?}",
        protocol.format(),
        model.image,
        model.tools,
        model.context_window
    );
    let details = super::metadata::capability_details(model);
    // 未声明任何扩展能力的旧目录保留 ID；原始元数据和显示名称不参与能力分组。
    if details.as_object().unwrap().values().all(Value::is_null) {
        legacy
    } else {
        format!("{legacy}|{details}")
    }
}

pub fn group_id(protocol: &Protocol, model: &Model) -> String {
    // 能力字段和部署数量会变化，不能因此拆散同模型或改变客户端访问 ID。
    format!(
        "{}--{}",
        model.id,
        &hash(&format!("model-route|{}|{}", model.id, protocol.format()))[..10]
    )
}

/// copilot/ 和 codex/ 只是内部命名空间，不是另一个模型。分组和展示都用去掉前缀的名字，
/// 这样同一模型跨 API、Copilot 与 Codex 订阅落在同一组，界面也不会出现前缀或路由哈希。
pub fn canonical_model_id(id: &str) -> &str {
    id.strip_prefix("copilot/")
        .or_else(|| id.strip_prefix("codex/"))
        .filter(|s| !s.is_empty())
        .unwrap_or(id)
}

pub fn source_prefix(source: &Source) -> String {
    if source.codex.is_some() {
        return "codex".into();
    }
    if source.copilot.is_some() {
        return "copilot".into();
    }
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in source.name.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '.' || ch == '_' {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !slug.is_empty() && !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
    }
    let slug = slug.trim_matches('-').to_string();
    if !slug.is_empty() {
        return slug;
    }
    let fallback: String = source
        .id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(10)
        .collect::<String>()
        .to_ascii_lowercase();
    if fallback.is_empty() {
        "provider".into()
    } else {
        fallback
    }
}

fn source_prefixes(providers: &[Source]) -> HashMap<String, String> {
    let mut raw: Vec<(&Source, String)> = providers
        .iter()
        .map(|s| (s, source_prefix(s)))
        .collect();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for (_, slug) in &raw {
        *counts.entry(slug.clone()).or_default() += 1;
    }
    let mut out = HashMap::new();
    for (source, slug) in raw.drain(..) {
        let unique = if counts.get(&slug).copied().unwrap_or(0) > 1 {
            format!("{slug}-{}", &hash(&source.id)[..4])
        } else {
            slug
        };
        out.insert(source.id.clone(), unique);
    }
    out
}

fn legacy_group_id(protocol: &Protocol, model: &Model) -> String {
    format!(
        "{}--{}",
        model.id,
        &hash(&format!("{}|{}", model.id, signature(protocol, model)))[..10]
    )
}

pub fn resolve_group<'a>(groups: &'a [Group], id: &str) -> Option<&'a Group> {
    if let Some(group) = groups.iter().find(|g| g.id == id) {
        return Some(group);
    }
    let matches: Vec<_> = groups
        .iter()
        .filter(|g| g.model.id == id || g.legacy_ids.iter().any(|alias| alias == id))
        .collect();
    if matches.len() == 1 {
        Some(matches[0])
    } else {
        None
    }
}

fn group_prefixed_name(group: &Group) -> &str {
    if group.display_name.contains('/') {
        &group.display_name
    } else {
        &group.model.id
    }
}

fn group_prefers_prefix(group: &Group, bare_counts: &HashMap<String, usize>) -> bool {
    if group.model.id.starts_with("codex/") || group.model.id.starts_with("copilot/") {
        return true;
    }
    let bare = canonical_model_id(&group.model.id);
    bare_counts.get(bare).copied().unwrap_or(0) > 1
}

fn public_name_index(groups: &[Group]) -> super::names::Names<'_> {
    let mut bare_counts: HashMap<String, usize> = HashMap::new();
    for group in groups {
        if !group.blocked {
            *bare_counts
                .entry(canonical_model_id(&group.model.id).to_string())
                .or_default() += 1;
        }
    }
    let metas: Vec<(&Group, bool)> = groups
        .iter()
        .map(|g| (g, group_prefers_prefix(g, &bare_counts)))
        .collect();
    super::names::Names::new(metas.into_iter().map(|(group, prefer_prefix)| {
        super::names::RouteName {
            id: &group.id,
            model: &group.model.id,
            prefixed: group_prefixed_name(group),
            prefer_prefix,
            legacy: &group.legacy_ids,
        }
    }))
}

/// External model names may have safe convenience aliases. Internal policies still
/// use resolve_group so adding a public alias cannot change persisted fallback graphs.
pub fn resolve_public_group<'a>(groups: &'a [Group], name: &str) -> Option<&'a Group> {
    let index = public_name_index(groups);
    if let Some(found) = index.resolve(name).and_then(|i| groups.get(i)) {
        return Some(found);
    }
    if let (base, Some(_effort)) = super::metadata::split_model_effort(name) {
        return index.resolve(base).and_then(|i| groups.get(i));
    }
    None
}

pub fn deployment_version(source: &Source, model: &Model) -> String {
    hash(&format!(
        "{}|{}",
        super::keys::credential_version(source),
        super::endpoints::protocol(model).format()
    ))
}

impl Document {
    pub fn load(db: &Database) -> Result<Self, String> {
        match db.get_setting(DOCUMENT_KEY).map_err(|e| e.to_string())? {
            Some(text) => serde_json::from_str(&text).map_err(|e| format!("模型目录损坏：{e}")),
            None => Ok(Self::default()),
        }
    }
    pub fn save(&mut self, db: &Database) -> Result<(), String> {
        self.revision += 1;
        db.set_setting(
            DOCUMENT_KEY,
            &serde_json::to_string(self).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())
    }
    pub fn groups(&self) -> Vec<Group> {
        // 不再跨 Provider 聚合：每个 Provider 的每个启用模型独立成组。
        // 订阅来源（codex/、copilot/）始终带前缀；API 来源在与其他来源同名时自动加 <provider>/<model> 前缀。
        let prefixes = source_prefixes(&self.providers);
        let mut route_counts: HashMap<(String, String), usize> = HashMap::new();
        for source in &self.providers {
            for model in &source.models {
                if !self.blocked_models.contains(&model.id) && (!source.enabled || !model.enabled) {
                    continue;
                }
                let protocol = super::endpoints::protocol(model);
                *route_counts
                    .entry((model.id.clone(), protocol.format().to_string()))
                    .or_default() += 1;
            }
        }

        let mut groups: BTreeMap<(String, String, String), Group> = BTreeMap::new();
        for source in &self.providers {
            let prefix = prefixes
                .get(&source.id)
                .cloned()
                .unwrap_or_else(|| source_prefix(source));
            for model in &source.models {
                if !self.blocked_models.contains(&model.id) && (!source.enabled || !model.enabled) {
                    continue;
                }
                let protocol = super::endpoints::protocol(model);
                let canonical = canonical_model_id(&model.id);
                let prefixed = format!("{prefix}/{canonical}");
                let base_id = group_id(&protocol, model);
                let shared_route = route_counts
                    .get(&(model.id.clone(), protocol.format().to_string()))
                    .copied()
                    .unwrap_or(0)
                    > 1;
                let id = if shared_route {
                    format!(
                        "{prefixed}--{}",
                        &hash(&format!(
                            "source-route|{}|{}|{}",
                            source.id,
                            model.id,
                            protocol.format()
                        ))[..10]
                    )
                } else {
                    base_id.clone()
                };
                let mut legacy_ids = vec![];
                for alias in [
                    base_id,
                    legacy_group_id(&protocol, model),
                    legacy_group_id(&source.protocol, model),
                    group_id(&source.protocol, model),
                ] {
                    if alias != id && !legacy_ids.contains(&alias) {
                        legacy_ids.push(alias);
                    }
                }
                let mode = if model.protocol_override.is_some() {
                    "manual"
                } else {
                    "auto"
                };
                let key = (
                    prefixed.clone(),
                    source.id.clone(),
                    protocol.format().to_string(),
                );
                let mut model_copy = model.clone();
                super::limits::apply(&mut model_copy);
                let group = Group {
                    id,
                    public_id: String::new(),
                    display_name: prefixed,
                    model_ids: vec![model.id.clone()],
                    model: model_copy,
                    protocol,
                    protocol_mode: mode,
                    automatic_protocol: super::endpoints::automatic_protocol(&model.id),
                    legacy_ids,
                    routing_error: None,
                    blocked: self.blocked_models.contains(&model.id),
                    provider_ids: vec![source.id.clone()],
                    provider_names: vec![source.name.clone()],
                    policy: Policy::default(),
                };
                groups.insert(key, group);
            }
        }
        let mut groups: Vec<_> = groups.into_values().collect();
        for group in &mut groups {
            if let Some(policy) = self.policies.get(&group.id) {
                group.policy = policy.clone();
                continue;
            }
            let mut candidates: Vec<&Policy> = vec![];
            for id in &group.legacy_ids {
                if let Some(policy) = self.policies.get(id) {
                    if !candidates.contains(&policy) {
                        candidates.push(policy);
                    }
                }
            }
            match candidates.as_slice() {
                [] => {}
                [policy] => group.policy = (*policy).clone(),
                _ => {
                    group.routing_error =
                        Some("合并前的路由策略存在冲突，请为此组重新保存路由策略".into())
                }
            }
        }
        let names = public_name_index(&groups);
        let preferred: Vec<_> = (0..groups.len())
            .map(|index| names.preferred(index).to_string())
            .collect();
        for (group, public_id) in groups.iter_mut().zip(preferred) {
            // 展示名与对外模型名保持一致（不把路由哈希带上界面）：
            // 若 public_id 退回路由哈希，保留干净的 prefixed 展示名。
            if !public_id.contains("--") {
                group.display_name = public_id.clone();
            }
            group.public_id = public_id;
        }
        groups
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.providers.len() > 100 {
            return Err("最多 100 个 Provider".into());
        }
        let mut ids = HashSet::new();
        for source in &self.providers {
            if !ids.insert(&source.id) || source.id.is_empty() {
                return Err("Provider 标识重复或为空".into());
            }
            if source.name.trim().is_empty() || source.name.len() > 200 {
                return Err("Provider 名称无效".into());
            }
            validate_url(&source.base_url)?;
            if let Some(binding) = &source.copilot {
                if source.id != super::copilot::PROVIDER_ID
                    || source.base_url != "https://api.githubcopilot.com"
                    || source.key_ref.is_some()
                    || !source.key_env.is_empty()
                    || binding.account_id.parse::<u64>().is_err()
                    || uuid::Uuid::parse_str(&binding.grant_id).is_err()
                {
                    return Err("Copilot 账号绑定或连接配置无效，请通过 GitHub 登录入口连接".into());
                }
                if source.models.iter().any(|m| {
                    !m.id.starts_with("copilot/")
                        || !matches!(
                            m.protocol_override,
                            Some(
                                Protocol::OpenaiChat
                                    | Protocol::OpenaiResponses
                                    | Protocol::Anthropic
                            )
                        )
                }) {
                    return Err("Copilot 目录或 Endpoint 无效，请刷新模型".into());
                }
            } else if source.models.iter().any(|m| m.id.starts_with("copilot/")) {
                return Err("copilot/ 模型命名空间只供独立 Copilot 来源使用".into());
            }
            if let Some(binding) = &source.codex {
                if source.id != super::codex_sub::PROVIDER_ID
                    || source.base_url != super::codex_sub::API_ROOT
                    || source.key_ref.is_some()
                    || !source.key_env.is_empty()
                    || binding.account_id.is_empty()
                    || uuid::Uuid::parse_str(&binding.grant_id).is_err()
                {
                    return Err("Codex 订阅绑定或连接配置无效，请通过 Codex 订阅入口连接".into());
                }
                if source.models.iter().any(|m| {
                    !m.id.starts_with("codex/")
                        || m.protocol_override != Some(Protocol::OpenaiResponses)
                }) {
                    return Err("Codex 订阅目录或 Endpoint 无效，请刷新模型".into());
                }
            } else if source.models.iter().any(|m| m.id.starts_with("codex/")) {
                return Err("codex/ 模型命名空间只供 Codex 订阅来源使用".into());
            }
            if let Some(reference) = &source.key_ref {
                if uuid::Uuid::parse_str(reference).is_err() {
                    return Err("密钥引用无效，请重新保存 API Key".into());
                }
                if !source.key_env.is_empty() {
                    return Err("请选择 API Key 或环境变量中的一种鉴权方式".into());
                }
            }
            if !source.key_env.is_empty()
                && (!source
                    .key_env
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    || source.key_env.as_bytes()[0].is_ascii_digit())
            {
                return Err("密钥只填写环境变量名称，例如 OPENAI_API_KEY".into());
            }
            if source.models.len() > 2000 {
                return Err("单个 Provider 最多 2000 个模型".into());
            }
            let mut models = HashSet::new();
            for model in &source.models {
                if model.id.trim() != model.id
                    || model.id.is_empty()
                    || model.id.len() > 200
                    || model.id.chars().any(char::is_control)
                    || !models.insert(&model.id)
                {
                    return Err("模型标识为空、重复或包含非法字符".into());
                }
                if model.max_output_tokens == Some(0) {
                    return Err("输出上限必须大于零".into());
                }
                if model.context_window == Some(0) {
                    return Err("上下文窗口必须大于零".into());
                }
            }
        }
        let groups = self.groups();
        for group in &groups {
            if group.blocked {
                continue;
            }
            if let Some(error) = &group.routing_error {
                return Err(error.clone());
            }
            if group.policy.fallbacks.len() > 3 {
                return Err("最多设置三个后备模型".into());
            }
            for target in &group.policy.fallbacks {
                let other =
                    resolve_group(&groups, target).ok_or("后备模型已不存在、禁用或有歧义")?;
                if group.model.id.starts_with("copilot/") || other.model.id.starts_with("copilot/")
                {
                    return Err("Copilot 第一版使用独立路由，不参与跨来源或跨模型回退".into());
                }
                if other.blocked {
                    continue;
                }
                if signature(&group.protocol, &group.model)
                    != signature(&other.protocol, &other.model)
                {
                    return Err("Fallback 的协议、模态、工具和上下文能力必须一致".into());
                }
            }
            let mut visited = HashSet::new();
            Self::visit(&groups, &group.id, &mut visited)?;
        }
        Ok(())
    }
    fn visit(groups: &[Group], id: &str, path: &mut HashSet<String>) -> Result<(), String> {
        let group = resolve_group(groups, id).ok_or("后备模型已不可用")?;
        if group.blocked {
            return Ok(());
        }
        if !path.insert(group.id.clone()) {
            return Err("Fallback 不能形成循环".into());
        }
        for target in &group.policy.fallbacks {
            Self::visit(groups, target, path)?;
        }
        path.remove(&group.id);
        Ok(())
    }
}

pub fn validate_url(raw: &str) -> Result<(), String> {
    let url = url::Url::parse(raw).map_err(|_| "API 地址无效")?;
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("API 地址不能含凭据、查询参数或片段".into());
    }
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if url.host_str().is_none() || !(url.scheme() == "https" || (local && url.scheme() == "http")) {
        return Err("远端 API 必须使用 HTTPS；仅本机允许 HTTP".into());
    }
    Ok(())
}

pub fn credentials(source: &Source) -> Result<String, String> {
    super::keys::resolve(source, &super::keys::FileKeyStore::default())
}

pub fn endpoint(source: &Source, path: &str) -> String {
    let base = source.base_url.trim_end_matches('/');
    if base.ends_with("/v1") {
        format!("{base}/{path}")
    } else {
        format!("{base}/v1/{path}")
    }
}

/// Azure Foundry 用 `/{surface}/v1/...` 区分 API 面：OpenAI 走 `/openai/v1`，
/// Anthropic 走 `/anthropic/v1`。目录发现固定走 OpenAI 面；模型调用要按协议换面，
/// 否则 Anthropic 模型会打到 `/openai/v1/messages` 得 404。
pub fn surface_base(base: &str, protocol: &Protocol) -> String {
    let base = base.trim_end_matches('/');
    let (from, to) = match protocol {
        Protocol::Anthropic => ("/openai/v1", "/anthropic/v1"),
        Protocol::OpenaiChat | Protocol::OpenaiResponses => ("/anthropic/v1", "/openai/v1"),
    };
    match base.strip_suffix(from) {
        Some(stem) => format!("{stem}{to}"),
        None => base.to_string(),
    }
}

/// 模型调用的上游地址。与 `endpoint()`（目录发现）不同，这里按协议换 API 面。
pub fn model_endpoint(source: &Source, protocol: &Protocol) -> String {
    let base = surface_base(source.base_url.trim_end_matches('/'), protocol);
    if base.ends_with("/v1") {
        format!("{base}/{}", protocol.endpoint())
    } else {
        format!("{base}/v1/{}", protocol.endpoint())
    }
}

pub fn upstream_provider(source: &Source, model: &Model, app: &str) -> Result<Provider, String> {
    if source.copilot.is_some() {
        return Err("Copilot 需要由账号凭据解析器转发".into());
    }
    if source.codex.is_some() {
        return Err("Codex 订阅需要由订阅凭据解析器转发".into());
    }
    upstream_provider_with_key(source, model, app, &credentials(source)?)
}
/// Azure AD Client Credentials 配置完整（租户 + 客户端）
pub fn is_azure_ad(source: &Source) -> bool {
    source
        .azure_tenant_id
        .as_deref()
        .is_some_and(|value| !value.is_empty())
        && source
            .azure_client_id
            .as_deref()
            .is_some_and(|value| !value.is_empty())
}
pub fn upstream_provider_with_key(
    source: &Source,
    model: &Model,
    app: &str,
    key: &str,
) -> Result<Provider, String> {
    let mut effective_source = source.clone();
    effective_source.protocol = super::endpoints::protocol(model);
    let version = deployment_version(source, model);
    let source = &effective_source;
    // 换 API 面：Anthropic 模型要走 /anthropic/v1，不是配置里的 /openai/v1。
    let base = surface_base(source.base_url.trim_end_matches('/'), &source.protocol);
    let mut config = if app == "claude" {
        json!({"env": {"ANTHROPIC_BASE_URL": base, "ANTHROPIC_AUTH_TOKEN": key, "ANTHROPIC_MODEL": model.id}, "api_format": source.protocol.format()})
    } else {
        let base = if base.ends_with("/v1") {
            base.to_string()
        } else {
            format!("{base}/v1")
        };
        json!({"base_url": base, "model": model.id, "auth": {"OPENAI_API_KEY": key}, "api_format": source.protocol.format(), "config": format!("model = {}\nmodel_provider = \"manual\"\n[model_providers.manual]\nname = \"manual\"\nbase_url = {}\nwire_api = \"responses\"\n", json!(model.id), json!(base))})
    };
    // 只存在请求快照里，绝不调用上游 ProviderService 的 live 写入路径。
    config["manual_upstream_model"] = json!(model.id);
    config["manual_credential_version"] = json!(version);
    if let Some(efforts) = super::metadata::effective_reasoning_levels(model) {
        config["manual_supported_reasoning_efforts"] = json!(efforts);
    }
    // Azure AD：key 是 client_secret，转发器用它换 Bearer token，不再当 API Key 发出。
    if is_azure_ad(source) {
        config["azureTenantId"] = json!(source.azure_tenant_id.as_deref().unwrap_or_default());
        config["azureClientId"] = json!(source.azure_client_id.as_deref().unwrap_or_default());
        config["azureClientSecret"] = json!(key);
    }
    Ok(Provider::with_id(
        source.id.clone(),
        source.name.clone(),
        config,
        None,
    ))
}

pub fn public_models(doc: &Document) -> Value {
    let groups = doc.groups();
    let names = public_name_index(&groups);
    json!({"object": "list", "data": groups.iter().enumerate().filter(|(_,g)| !g.blocked).map(|(index,g)| json!({
        "id": g.public_id, "route_id": g.id, "object": "model", "owned_by": "lumagate",
        "name": g.model.name.as_deref().unwrap_or(&g.model.id), "protocol": g.protocol,
        "endpoint": format!("/v1/{}", g.protocol.endpoint()), "endpoint_source": g.protocol_mode,
        "aliases":names.aliases(index), "routing_error":g.routing_error,
        "deployments": g.provider_ids.len(),
        "deployment_tests": g.provider_ids.iter().zip(&g.provider_names).map(|(id, name)| json!({
            "provider_id":id,"provider_name":name,"result":doc.tests.get(&test_key(&g.id, id))
        })).collect::<Vec<_>>(),
        "context_window": g.model.context_window, "max_output_tokens": g.model.max_output_tokens,
        "limits_source": g.model.limits_source,
        "reasoning": g.model.reasoning, "supported_reasoning_levels": g.model.reasoning_levels,
        "thinking_types": g.model.thinking_types, "supports_reasoning_summaries": g.model.reasoning_summaries,
        "default_reasoning_level": g.model.default_reasoning_level,
        "supported_parameters": g.model.supported_parameters,
        "architecture": {"input_modalities":super::modalities::declared_input(&g.model),"output_modalities":g.model.output_modalities},
        "capabilities": {"tools":g.model.tools}
    })).collect::<Vec<_>>()})
}

#[cfg(test)]
mod tests {
    use super::*;
    pub fn source(id: &str) -> Source {
        Source {
            id: id.into(),
            name: id.into(),
            base_url: "http://127.0.0.1:1234/v1".into(),
            key_env: String::new(),
            key_ref: None,
            azure_tenant_id: None,
            azure_client_id: None,
            copilot: None,
            codex: None,
            protocol: Protocol::OpenaiChat,
            enabled: true,
            cost_estimation_enabled: true,
            models: vec![Model {
                id: "model-a".into(),
                image: false,
                tools: None,
                context_window: None,
                enabled: true,
                ..Model::default()
            }],
        }
    }
    #[test]
    fn azure_foundry_surface_follows_protocol() {
        let openai = "https://liwei-m6u2eooi-eastus2.services.ai.azure.com/openai/v1";
        let anthropic = "https://liwei-m6u2eooi-eastus2.services.ai.azure.com/anthropic/v1";
        assert_eq!(surface_base(openai, &Protocol::Anthropic), anthropic);
        assert_eq!(surface_base(openai, &Protocol::OpenaiChat), openai);
        assert_eq!(surface_base(anthropic, &Protocol::OpenaiChat), openai);
        assert_eq!(surface_base(anthropic, &Protocol::Anthropic), anthropic);
        // 非 Azure Foundry 的 base 不动，避免误伤官方 Anthropic / OpenAI 端点。
        for base in ["https://api.anthropic.com/v1", "https://api.openai.com/v1"] {
            for protocol in [Protocol::Anthropic, Protocol::OpenaiChat, Protocol::OpenaiResponses] {
                assert_eq!(surface_base(base, &protocol), base);
            }
        }
    }

    #[test]
    fn model_endpoint_picks_surface_and_path_by_protocol() {
        let mut src = source("azure");
        src.base_url = "https://liwei-m6u2eooi-eastus2.services.ai.azure.com/openai/v1".into();
        assert_eq!(
            model_endpoint(&src, &Protocol::Anthropic),
            "https://liwei-m6u2eooi-eastus2.services.ai.azure.com/anthropic/v1/messages"
        );
        assert_eq!(
            model_endpoint(&src, &Protocol::OpenaiChat),
            "https://liwei-m6u2eooi-eastus2.services.ai.azure.com/openai/v1/chat/completions"
        );
        assert_eq!(
            model_endpoint(&src, &Protocol::OpenaiResponses),
            "https://liwei-m6u2eooi-eastus2.services.ai.azure.com/openai/v1/responses"
        );
        // 目录发现固定走 OpenAI 面，不受模型协议影响。
        src.protocol = Protocol::Anthropic;
        assert_eq!(
            endpoint(&src, "models"),
            "https://liwei-m6u2eooi-eastus2.services.ai.azure.com/openai/v1/models"
        );
    }

    #[test]
    fn legacy_provider_cost_participation_defaults_on_and_roundtrips_off() {
        let db = Database::memory().unwrap();
        let mut raw = serde_json::to_value(source("old-api")).unwrap();
        raw.as_object_mut().unwrap().remove("costEstimationEnabled");
        let parsed: Source = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(
            serde_json::to_value(&parsed).unwrap()["costEstimationEnabled"],
            true
        );
        raw["costEstimationEnabled"] = json!(false);
        let mut doc = Document {
            providers: vec![serde_json::from_value(raw).unwrap()],
            ..Document::default()
        };
        doc.save(&db).unwrap();
        let restored = Document::load(&db).unwrap();
        assert_eq!(
            serde_json::to_value(&restored.providers[0]).unwrap()["costEstimationEnabled"],
            false
        );
        assert!(restored.providers[0].enabled);
    }
    #[test]
    fn groups_keep_providers_separate_with_provider_prefix() {
        let mut doc = Document::default();
        doc.providers = vec![source("a"), source("b")];
        let groups = doc.groups();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].provider_ids, vec!["a"]);
        assert_eq!(groups[1].provider_ids, vec!["b"]);
        assert_eq!(groups[0].public_id, "a/model-a");
        assert_eq!(groups[1].public_id, "b/model-a");
        assert_eq!(groups[0].display_name, "a/model-a");
        assert_eq!(groups[1].display_name, "b/model-a");

        // Distinct model names on single API providers stay clean without forced prefix.
        doc.providers[1].models[0].id = "model-a-20260101".into();
        let groups = doc.groups();
        assert_eq!(groups.len(), 2);
        let pub_ids: Vec<&str> = groups.iter().map(|g| g.public_id.as_str()).collect();
        assert!(pub_ids.contains(&"model-a"));
        assert!(pub_ids.contains(&"model-a-20260101"));
    }

    #[test]
    fn codex_and_copilot_same_model_are_separate_and_prefixed() {
        let mut doc = Document::default();
        let mut codex = source("codex-subscription");
        codex.name = "Codex 订阅".into();
        codex.codex = Some(super::super::codex_sub::Binding {
            account_id: "acct".into(),
            grant_id: "grant".into(),
        });
        codex.models[0].id = "codex/gpt-6.1".into();
        codex.models[0].protocol_override = Some(Protocol::OpenaiResponses);

        let mut cp = source("copilot-personal");
        cp.name = "GitHub Copilot".into();
        cp.copilot = Some(super::super::copilot::Binding {
            account_id: "123".into(),
            grant_id: "grant".into(),
        });
        cp.models[0].id = "copilot/gpt-6.1".into();
        cp.models[0].protocol_override = Some(Protocol::OpenaiResponses);

        doc.providers = vec![codex, cp];
        let groups = doc.groups();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].public_id, "codex/gpt-6.1");
        assert_eq!(groups[0].display_name, "codex/gpt-6.1");
        assert_eq!(groups[0].provider_ids, vec!["codex-subscription"]);
        assert_eq!(groups[1].public_id, "copilot/gpt-6.1");
        assert_eq!(groups[1].display_name, "copilot/gpt-6.1");
        assert_eq!(groups[1].provider_ids, vec!["copilot-personal"]);

        assert_eq!(
            resolve_public_group(&groups, "codex/gpt-6.1").unwrap().provider_ids,
            vec!["codex-subscription"]
        );
        assert_eq!(
            resolve_public_group(&groups, "copilot/gpt-6.1").unwrap().provider_ids,
            vec!["copilot-personal"]
        );
        assert!(resolve_public_group(&groups, "gpt-6.1").is_none());
    }

    #[test]
    fn rejects_cycles_and_remote_plaintext() {
        let mut doc = Document::default();
        doc.providers = vec![source("a")];
        let id = doc.groups()[0].id.clone();
        doc.policies.insert(
            id.clone(),
            Policy {
                fallbacks: vec![id],
                ..Policy::default()
            },
        );
        assert!(doc.validate().is_err());
        assert!(validate_url("http://example.com/v1").is_err());
        assert!(validate_url("https://example.com/v1?key=secret").is_err());
    }

    #[test]
    fn colliding_same_model_across_two_providers_disambiguates_with_prefix() {
        let mut doc = Document::default();
        let mut chat = source("chat");
        chat.models[0].id = "gpt-6-astra".into();
        chat.models[0].protocol_override = Some(Protocol::OpenaiChat);
        let mut responses = source("responses");
        responses.models[0].id = "gpt-6-astra".into();
        responses.models[0].protocol_override = Some(Protocol::OpenaiResponses);
        doc.providers = vec![chat, responses];
        let groups = doc.groups();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].public_id, "chat/gpt-6-astra");
        assert_eq!(groups[1].public_id, "responses/gpt-6-astra");
        for group in &groups {
            assert!(!group.display_name.contains("--"), "路由哈希不该上界面");
            assert!(resolve_public_group(&groups, &group.public_id).is_some());
        }
    }
}
