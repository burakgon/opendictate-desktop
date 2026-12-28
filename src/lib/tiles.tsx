// The picture of a saved command: a sign on a small tile. Which one it is stands in the command itself, and as long as
// nobody chose one it is found from its name.

import type { ReactNode } from "react";
import { Again, Ask, Code, Globe, List, Mail, Pen, Quote, Shorter, Smile, Tick, Wand } from "../components/icons";

export interface Tile {
  id: string;
  name: string;
  tint: string;
  icon: ReactNode;
  /** Words in a name that lead to it. */
  words: RegExp;
}
export const TILES: Tile[] = [
  { id: "check", name: "Check", tint: "coral", icon: <Tick />, words: /spell|gramm|fix|correct|check/i },
  { id: "short", name: "Shorter", tint: "violet", icon: <Shorter />, words: /short|brief|cut|sum/i },
  { id: "world", name: "Translate", tint: "blue", icon: <Globe />, words: /translat|english|spanish|german|french|turkish|to [A-Z]/i },
  { id: "smile", name: "Friendlier", tint: "gold", icon: <Smile />, words: /friend|warm|kind|nice/i },
  { id: "list", name: "List", tint: "pink", icon: <List />, words: /list|bullet|point/i },
  { id: "mail", name: "Reply", tint: "wine", icon: <Mail />, words: /mail|reply|answer|letter/i },
  { id: "pen", name: "Rewrite", tint: "graphite", icon: <Pen />, words: /formal|rewrite|style|polish/i },
  { id: "quote", name: "Quote", tint: "graphite", icon: <Quote />, words: /quote|cite/i },
  { id: "ask", name: "Explain", tint: "blue", icon: <Ask />, words: /explain|ask|simple/i },
  { id: "code", name: "Code", tint: "night", icon: <Code />, words: /code|comment|commit/i },
  { id: "again", name: "Again", tint: "violet", icon: <Again />, words: /again|other/i },
  { id: "wand", name: "Anything", tint: "graphite", icon: <Wand />, words: /./ },
];
export const tileOf = (a: { name: string; icon: string }): Tile => TILES.find((t) => t.id === a.icon) ?? TILES.find((t) => t.words.test(a.name)) ?? TILES[TILES.length - 1];
