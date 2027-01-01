use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub struct CategoryDef {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub icon: &'static str,
}

pub const CATEGORIES: &[CategoryDef] = &[
    CategoryDef {
        id: "dev",
        title: "Разработка и архитектура",
        description: "Планирование, спецификации, TDD, отладка, ревью, рефакторинг, архитектура.",
        icon: "code-2",
    },
    CategoryDef {
        id: "languages",
        title: "Языки и фреймворки",
        description: "Python, JS/TS, React, Next.js, Angular, Django, FastAPI, .NET, Go, Rust, C++, мобильные.",
        icon: "braces",
    },
    CategoryDef {
        id: "infra",
        title: "Инфраструктура и DevOps",
        description: "Docker, Kubernetes, CI/CD, IaC, облака, сети, SRE, инциденты, базы данных.",
        icon: "server",
    },
    CategoryDef {
        id: "security",
        title: "Безопасность и качество",
        description: "Аудит кода, AppSec, тестирование, доступность, соответствие требованиям.",
        icon: "shield-check",
    },
    CategoryDef {
        id: "data-ai",
        title: "Данные и AI/ML",
        description: "Data engineering, машинное обучение, LLM, evals, LLMOps, наблюдаемость.",
        icon: "brain-circuit",
    },
    CategoryDef {
        id: "planning",
        title: "Планирование и агентные workflow",
        description: "Декомпозиция, субагенты, контекст, память, долгие задачи, оркестрация.",
        icon: "workflow",
    },
    CategoryDef {
        id: "office",
        title: "Документы и офис",
        description: "Word, Excel, PowerPoint, PDF, OCR, презентации, отчёты.",
        icon: "file-text",
    },
    CategoryDef {
        id: "design",
        title: "Дизайн и медиа",
        description: "UI/UX, дизайн-системы, диаграммы, изображения, видео, анимация, Blender, Remotion.",
        icon: "palette",
    },
    CategoryDef {
        id: "writing",
        title: "Тексты и коммуникации",
        description: "Редактура, контент, письма, резюме, встречи, обучение, переводы.",
        icon: "pen-line",
    },
    CategoryDef {
        id: "research",
        title: "Исследования и аналитика",
        description: "Deep research, рыночные и конкурентные исследования, академия, статистика.",
        icon: "search",
    },
    CategoryDef {
        id: "product",
        title: "Продукт, бизнес и маркетинг",
        description: "Product management, PRD, growth, SEO, реклама, продажи, финансы, HR, право.",
        icon: "briefcase",
    },
    CategoryDef {
        id: "integrations",
        title: "Интеграции и автоматизация",
        description: "SaaS, MCP, браузер, GitHub, мессенджеры, соцсети, рабочие процессы.",
        icon: "plug",
    },
    CategoryDef {
        id: "1c",
        title: "1С:Предприятие",
        description: "Разработка, доработка и эксплуатация 1С: BSL, метаданные, формы, СКД, расширения, БСП, тестирование.",
        icon: "database",
    },
    CategoryDef {
        id: "specialized",
        title: "Специализированные домены",
        description: "Игры, embedded, blockchain, fintech, медицина, IoT, CAD, Roblox и другое.",
        icon: "puzzle",
    },
    CategoryDef {
        id: "meta",
        title: "Мета-навыки и AI governance",
        description: "Создание и улучшение навыков, поиск, политики, guardrails, управление рисками.",
        icon: "wand-sparkles",
    },
];

pub fn categories() -> &'static [CategoryDef] {
    CATEGORIES
}

pub fn category_ids() -> Vec<&'static str> {
    CATEGORIES.iter().map(|c| c.id).collect()
}

struct Rule {
    id: &'static str,
    keywords: &'static [&'static str],
}

const RULES: &[Rule] = &[
    Rule {
        id: "office",
        keywords: &[
            "docx", "xlsx", "pptx", "pdf", "word", "excel", "powerpoint", "office", "officecli",
            "spreadsheet", "presentation", "presentations", "slides", "slide", "ocr", "markitdown",
            "doc coauthoring", "document generation", "document conversion", "invoice", "resume",
            "tailored resume", "report generation", "excel formula", "table extraction",
        ],
    },
    Rule {
        id: "meta",
        keywords: &[
            "skill creator", "skill creator", "skill authoring", "skill doc", "skill optimizer",
            "skill miner", "skill generalizer", "skill personalizer", "find skills", "agent installer",
            "ai governance", "governance", "guardrail", "model risk", "responsible ai", "policy",
            "policies", "agnostic", "agent team setup", "create skill", "skill development",
            "security scan for skills", "prompt injection", "skillspector", "ai safety",
            "skill share", "skill improvement", "agent config", "harness audit",
        ],
    },
    Rule {
        id: "security",
        keywords: &[
            "security", "secure", "audit", "auditor", "pentest", "penetration", "vulnerability",
            "vuln", "exploit", "bug hunter", "bug bounty", "reverse", "malware", "forensics",
            "threat", "red team", "red teaming", "redteam", "osint", "compliance", "hipaa", "lgpd",
            "gdpr", "privacy", "accessibility", "wcag", "codeql", "appsec", "sast", "dast",
            "secret scanning", "supply chain", "incident response", "chaos", "quality", "reviewer",
            "code review", "differential review", "security audit", "ad security", "shell safety",
        ],
    },
    Rule {
        id: "data-ai",
        keywords: &[
            "ai", "ml", "machine learning", "deep learning", "llm", "rag", "embedding", "evals",
            "eval", "evaluation", "prompt", "data", "data engineer", "data science", "data scientist",
            "analytics", "pandas", "numpy", "mlops", "databricks", "huggingface", "hugging face",
            "fine tuning", "finetuning", "training", "inference", "vector", "database optimizer",
            "statistics", "statistical", "ab test", "a b test", "cohort", "observability", "diffusion",
            "model", "models", "ai engineer", "llm architect", "llmops", "sagemaker", "huggingface hub",
            "dataset", "datasets", "benchmark", "benchmarking",
        ],
    },
    Rule {
        id: "planning",
        keywords: &[
            "planning", "plan", "plans", "brainstorm", "brainstorming", "spec driven", "spec",
            "workflow", "orchestration", "orchestrator", "multi agent", "subagent", "subagents",
            "memory", "context engineering", "context manager", "handoff", "task distribution",
            "decomposition", "hyperplan", "sdd", "ship it", "executing plans", "writing plans",
            "codebase orchestrator", "agent organizer", "structured project", "idea to plan",
            "project execution", "write a plan", "implementation plan", "task breakdown",
            "planning with files", "sessions", "long running", "agent teams", "parallel agents",
        ],
    },
    Rule {
        id: "design",
        keywords: &[
            "design", "ui", "ux", "ui ux", "figma", "theme", "themes", "brand", "branding",
            "canvas", "art", "diagram", "diagrams", "image", "images", "video", "media", "blender",
            "remotion", "animation", "animate", "photo", "banner", "logo", "svg", "typography",
            "visual", "creative", "gif", "storytelling", "slides design", "ppt design",
            "presentation design", "frontend design", "web design", "design system", "design systems",
            "motion", "motion graphics", "3d", "render", "css", "tailwind", "ui styling",
            "interface", "infographic", "architecture diagram", "illustration",
        ],
    },
    Rule {
        id: "integrations",
        keywords: &[
            "composio", "mcp", "integration", "integrations", "api", "webhook", "webhooks", "slack",
            "github", "gitlab", "jira", "linear", "notion", "google", "gmail", "calendar", "telegram",
            "discord", "twitter", "linkedin", "reddit", "youtube", "browser", "playwright",
            "automation", "zapier", "airtable", "stripe", "shopify", "feishu", "lark", "dingtalk",
            "salesforce", "hubspot", "browser debugger", "mcp developer", "connectors", "connector",
            "atlassian", "agent mail", "composio cli", "playwright cli", "browser automation",
            "browser testing", "devtools", "chrome", "web scraping", "scraping", "crawler",
            "git safety", "github integration", "auto publish", "publishing",
        ],
    },
    Rule {
        id: "product",
        keywords: &[
            "product", "prd", "pm", "project management", "roadmap", "growth", "marketing", "seo",
            "ads", "advertising", "sales", "crm", "pricing", "finance", "financial", "accounting",
            "legal", "hr", "human resources", "recruiting", "customer", "support", "business",
            "startup", "ecommerce", "e commerce", "strategy", "okr", "kpi", "aeo", "backlog",
            "discovery", "user story", "user stories", "market", "positioning", "funnel",
            "monetization", "brand marketing", "cold email", "lead", "leads", "proposal", "invoices",
            "bookkeeping", "tax", "payroll", "operations", "customer success", "product manager",
            "product management", "business analyst", "competitor", "competitors", "pricing",
            "go to market", "gtm", "saas metrics", "retention", "conversion", "copywriting",
        ],
    },
    Rule {
        id: "research",
        keywords: &[
            "research", "deep research", "academic", "paper", "papers", "citation", "citations",
            "literature", "survey", "arxiv", "scholar", "scientific", "science", "fact check",
            "fact checking", "web search", "search", "last30days", "last 30 days", "market research",
            "competitive analysis", "competitor analysis", "data researcher", "docs researcher",
            "research analyst", "ab test analysis", "a b test analysis", "market researcher",
            "citation integrity", "thesis", "dissertation", "pubmed", "osm", "osint",
            "competitive analyst", "competitive research", "trend", "trends", "social search",
        ],
    },
    Rule {
        id: "writing",
        keywords: &[
            "writing", "write", "writer", "content", "copywriting", "blog", "article", "articles",
            "translation", "translate", "editing", "editor", "proofread", "proofreading",
            "communication", "communications", "email writing", "newsletter", "novel", "story",
            "storytelling", "transcript", "transcripts", "documentation", "docs", "technical writer",
            "content marketer", "content quality", "meeting insights", "resume", "cover letter",
            "learning", "teaching", "tutor", "course", "lesson", "notes", "summarize", "summary",
            "summarization", "article extractor", "content research writer", "article to note",
        ],
    },
    Rule {
        id: "languages",
        keywords: &[
            "python", "typescript", "javascript", "react", "react native", "next js", "nextjs",
            "vue", "nuxt", "angular", "svelte", "sveltekit", "node", "nodejs", "deno", "bun",
            "django", "fastapi", "flask", "spring", "spring boot", "java", "kotlin", "scala",
            "swift", "flutter", "dart", "golang", "go", "rust", "cpp", "c++", "csharp", "c#",
            "dotnet", ".net", "asp net", "php", "laravel", "ruby", "rails", "elixir", "erlang",
            "clojure", "haskell", "sql", "graphql", "postgres", "postgresql", "mysql", "sqlite",
            "tailwind", "zod", "zustand", "redux", "vite", "webpack", "jest", "vitest", "pytest",
            "playwright", "cypress", "html", "electron", "astro", "remix", "solid", "solidjs",
            "unity", "unreal", "react hook form", "shadcn", "expo", "powershell", "bash", "dbt",
            "polars", "duckdb", "pydantic", "asyncio", "fastapi expert", "python expert",
            "typescript expert", "golang pro", "cpp pro", "csharp developer", "java architect",
            "react expert", "nextjs developer", "vue expert", "angular architect", "django expert",
            "spring boot expert", "rust engineer", "sql pro", "mobile developer", "flutter expert",
            "react 19", "nextjs 15", "tailwind 4", "zod 4", "zustand 5", "django drf", "ai sdk 5",
            "typescript pro", "javascript pro", "python pro",
        ],
    },
    Rule {
        id: "infra",
        keywords: &[
            "kubernetes", "k8s", "docker", "terraform", "pulumi", "ansible", "helm", "aws",
            "azure", "gcp", "google cloud", "cloud", "devops", "ci cd", "github actions",
            "deployment", "deploy", "sre", "site reliability", "incident", "monitoring", "network",
            "nginx", "linux", "database administrator", "dba", "infrastructure", "infra", "backstage",
            "idp", "platform engineering", "golden path", "server", "servers", "datacenter",
            "cloudflare", "vercel", "netlify", "fly io", "self hosted", "selfhosted", "vps",
            "proxy", "dns", "storage", "security groups", "load balancer", "observability",
            "opentelemetry", "grafana", "prometheus", "incident responder", "deployment engineer",
            "devops engineer", "cloud architect", "kubernetes specialist", "docker expert",
            "terraform", "chaos engineer", "platform product manager", "backstage specialist",
        ],
    },
    Rule {
        id: "1c",
        keywords: &[
            "1c", "1cv8", "1cd", "bsl", "ibcmd", "onec", "one c", "1c enterprise", "v8std",
            "mxl", "epf", "erf", "cfe", "skd", "bsp", "configurator",
            "managed form", "managed forms", "query language", "external data processor",
            "configuration extension", "common module", "information base", "infobase",
            "metadata object", "spreadsheet document", "data composition schema",
        ],
    },
    Rule {
        id: "specialized",
        keywords: &[
            "game", "games", "game developer", "unity", "unreal", "godot", "roblox", "minecraft",
            "hoi4", "wow", "embedded", "firmware", "iot", "arduino", "raspberry", "blockchain",
            "web3", "solidity", "smart contract", "fintech", "banking", "payments", "ledger",
            "healthcare", "medical", "clinical", "ehr", "fhir", "pharmacy", "m365", "active directory",
            "sharepoint", "exchange", "robotics", "cad", "gd t", "ctq", "aerospace", "automotive",
            "energy", "agriculture", "chemistry", "biology", "bio", "physics", "mathematics", "math",
            "tcm", "qimen", "stock", "stocks", "trading", "a share", "crypto", "telecom", "5g",
            "blender rigging", "character animation", "drone", "gis", "surveying", "construction",
            "legal advisor", "au privacy", "public sector", "government", "defense", "aviation",
        ],
    },
    Rule {
        id: "dev",
        keywords: &[
            "developer", "development", "engineer", "engineering", "software", "code", "coding",
            "code review", "review", "reviewer", "debug", "debugging", "debugger", "bug", "bugs",
            "refactor", "refactoring", "architecture", "architect", "api design", "api designer",
            "feature", "feature forge", "tdd", "test driven", "testing", "tests", "spec",
            "spec driven", "domain modeling", "domain model", "codebase", "repository", "repo",
            "git", "git workflow", "commit", "commits", "pull request", "pr", "release", "releases",
            "changelog", "documentation", "docs", "legacy", "modernization", "migration", "build",
            "build engineer", "dependency manager", "dependencies", "monorepo", "cli", "sdk",
            "fullstack", "frontend", "backend", "database", "sql", "performance", "optimization",
            "observability", "instrumentation", "shipping", "launch", "code quality", "simplification",
            "code simplification", "domain driven", "ddd", "clean code", "patterns", "design patterns",
            "solid", "microservices", "cqrs", "event sourcing", "saga", "api", "api design",
            "contract", "openapi", "rest", "grpc", "mcp builder", "code mapper", "code explorer",
            "code architect", "code documenter", "codebase design", "diagnose", "diagnosing bugs",
            "testing", "test", "e2e", "unit test", "integration test", "qa", "triage",
            "static analysis", "lint", "linting", "formatter", "build system", "bundler",
            "monitoring", "incident", "code security", "security code", "review implementation",
            "pr review", "pr watcher", "watch pr", "ci", "cd", "pipeline", "release notes",
            "context engineering", "codebase orchestrator", "feature development",
        ],
    },
];

fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_space = true;
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '+' || ch == '#' {
            out.push(ch.to_ascii_lowercase());
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_string()
}

fn contains_keyword(haystack: &str, keyword: &str) -> bool {
    // Short keywords (erf, epf, bsp, mcp, ui, ...) must match whole tokens,
    // otherwise "erf" would match "performance" and misclassify skills.
    if keyword.len() <= 4 {
        return haystack.split(' ').any(|t| t == keyword);
    }
    haystack.contains(keyword)
}

/// Returns (category_id, matched_keywords sorted by strength).
pub fn classify_category(
    id: &str,
    display_name: &str,
    description: &str,
    default_category: Option<&str>,
    source_path: &str,
) -> (&'static str, Vec<String>) {
    let id_norm = normalize(id);
    let text_norm = normalize(&format!("{display_name} {description} {source_path}"));
    let default: &'static str = default_category
        .and_then(|d| CATEGORIES.iter().find(|c| c.id == d).map(|c| c.id))
        .unwrap_or("");

    let mut best: Option<(&'static str, f32, Vec<(String, f32)>)> = None;
    for rule in RULES {
        let mut score = if rule.id == default { 2.0 } else { 0.0 };
        let mut matched: Vec<(String, f32)> = Vec::new();
        for kw in rule.keywords {
            let norm_kw = normalize(kw);
            if norm_kw.is_empty() {
                continue;
            }
            let mut s = 0.0;
            if contains_keyword(&id_norm, &norm_kw) {
                s += 5.0;
            }
            if contains_keyword(&text_norm, &norm_kw) {
                s += 1.0;
            }
            if s > 0.0 {
                score += s;
                matched.push((norm_kw, s));
            }
        }
        if score <= 0.0 {
            continue;
        }
        matched.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        matched.truncate(5);
        let replace = match &best {
            None => true,
            Some((_, best_score, _)) => score > *best_score + 0.001,
        };
        if replace {
            best = Some((rule.id, score, matched));
        }
    }

    if let Some((id, _, matched)) = best {
        let tags = matched
            .into_iter()
            .map(|(k, _)| k.replace(' ', "-"))
            .take(4)
            .collect();
        (id, tags)
    } else if !default.is_empty() {
        (default, Vec::new())
    } else {
        ("dev", Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classification_examples() {
        assert_eq!(
            classify_category("docx", "DOCX", "Create Word documents", None, "").0,
            "office"
        );
        assert_eq!(
            classify_category(
                "security-audit",
                "Security Audit",
                "Multi-phase security audit",
                None,
                ""
            )
            .0,
            "security"
        );
        assert_eq!(
            classify_category(
                "nextjs-15",
                "Next.js 15",
                "React framework patterns",
                Some("languages"),
                ""
            )
            .0,
            "languages"
        );
        assert_eq!(
            classify_category(
                "kubernetes-specialist",
                "Kubernetes Specialist",
                "Cluster workload debugging",
                None,
                ""
            )
            .0,
            "infra"
        );
    }

    #[test]
    fn category_ids_unique() {
        let ids = category_ids();
        let mut sorted = ids.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(ids.len(), sorted.len());
    }
}
