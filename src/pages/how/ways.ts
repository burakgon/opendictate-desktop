import type { Place } from "../../lib/how";
import { Command } from "./Command";
import { Dictate } from "./Dictate";
import { Meet } from "./Meet";
import type { Way } from "./parts";

export const WAYS: Record<Place, Way> = { home: Dictate, meetings: Meet, commands: Command };
