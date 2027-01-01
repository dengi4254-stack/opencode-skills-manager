export interface ProfileDef {
  id: string;
  title: string;
  description: string;
  icon: string;
  accent: string;
  soft: string;
  skillIds: string[];
}

export const PROFILES: ProfileDef[] = [
  {
    id: "start",
    title: "Уверенный старт",
    description: "Базовый набор для ежедневной разработки: понять задачу, спланировать, написать тесты, проверить результат и сделать ревью.",
    icon: "spark",
    accent: "#b8432a",
    soft: "#fbe4de",
    skillIds: [
      "brainstorming",
      "writing-plans",
      "planning-with-files",
      "test-driven-development",
      "systematic-debugging",
      "verification-before-completion",
      "code-review",
      "skill-creator",
    ],
  },
  {
    id: "web",
    title: "Веб-разработчик",
    description: "React 19, Next.js 15, паттерны композиции, фронтенд-дизайн и визуальные гайдлайны для продуктовых интерфейсов.",
    icon: "braces",
    accent: "#3657c9",
    soft: "#e4eafb",
    skillIds: [
      "react-19",
      "nextjs-15",
      "react-best-practices",
      "composition-patterns",
      "frontend-design",
      "web-design-guidelines",
      "design",
    ],
  },
  {
    id: "devops",
    title: "DevOps и инфраструктура",
    description: "Контейнеры, Kubernetes, облачная архитектура, инциденты и аудит безопасности инфраструктуры.",
    icon: "server",
    accent: "#2f6b4f",
    soft: "#e2efe7",
    skillIds: [
      "kubernetes-specialist",
      "docker-expert",
      "cloud-architect",
      "devops-engineer",
      "incident-responder",
      "security-audit",
    ],
  },
  {
    id: "1c",
    title: "1С:Предприятие",
    description: "Разработка и доработка конфигураций 1С: маршрутизатор, конфигурация, метаданные, формы, СКД, запросы, BSL, расширения и выгрузка в XML.",
    icon: "database",
    accent: "#b45309",
    soft: "#fdebd3",
    skillIds: [
      "1c-config-router",
      "1c-cf-init",
      "1c-cf-info",
      "1c-cf-validate",
      "1c-meta-compile",
      "1c-form-compile",
      "1c-skd-compile",
      "1c-query-optimization",
      "1c-bsl-validate",
      "1c-code-review",
      "1c-cfe-init",
      "1c-db-dump-xml",
      "1c-bsp-api",
      "composing-1c-queries",
    ],
  },
  {
    id: "docs",
    title: "Документы и презентации",
    description: "Word, Excel, PowerPoint, PDF и аккуратная визуальная подача материалов.",
    icon: "doc",
    accent: "#a55b12",
    soft: "#f7ead9",
    skillIds: ["docx", "xlsx", "pptx", "pdf", "powerpoint-generation", "theme-factory"],
  },
  {
    id: "research",
    title: "Исследования",
    description: "Свежие обсуждения, глубокий анализ, рыночные исследования и работа с документацией.",
    icon: "searchDoc",
    accent: "#5b3fc4",
    soft: "#ece7fb",
    skillIds: ["last30days", "deep-research", "research-analyst", "market-researcher", "docs-researcher"],
  },
  {
    id: "ai",
    title: "AI-инженерия",
    description: "LLM-архитектура, данные, оценка качества, регрессионные тесты промптов и наблюдаемость.",
    icon: "cpu",
    accent: "#b8432a",
    soft: "#fbe4de",
    skillIds: [
      "ai-engineer",
      "llm-architect",
      "data-engineer",
      "eval-engineer",
      "prompt-regression-tester",
      "ai-observability-engineer",
    ],
  },
];
