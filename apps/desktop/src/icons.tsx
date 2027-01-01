import {
  Braces,
  BrainCircuit,
  Briefcase,
  Code,
  Database,
  FileText,
  LayoutGrid,
  Palette,
  PenLine,
  Plug,
  Puzzle,
  Search,
  Server,
  ShieldCheck,
  WandSparkles,
  Workflow,
  type LucideIcon,
} from "lucide-react";

const map: Record<string, LucideIcon> = {
  code: Code,
  braces: Braces,
  server: Server,
  shield: ShieldCheck,
  cpu: BrainCircuit,
  workflow: Workflow,
  doc: FileText,
  palette: Palette,
  pen: PenLine,
  searchDoc: Search,
  briefcase: Briefcase,
  plug: Plug,
  puzzle: Puzzle,
  spark: WandSparkles,
  grid: LayoutGrid,
  database: Database,
};

export function CategoryIcon({ name, size = 18 }: { name: string; size?: number }) {
  const Icon = map[name] ?? Code;
  return <Icon size={size} strokeWidth={2} />;
}
