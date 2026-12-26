// The apps' own logos, by catalog id. An app the launcher doesn't know yet (added to the catalog
// later) shows its letter mark instead.
import catail from "../assets/apps/catail.png";
import convert from "../assets/apps/convert.png";
import launcher from "../assets/apps/launcher.png";
import nearroom from "../assets/apps/nearroom.png";
import pdf from "../assets/apps/pdf.png";

const ICONS: Record<string, string> = { catail, convert, pdf, nearroom, launcher };

export const iconOf = (id: string): string | null => ICONS[id] ?? null;
