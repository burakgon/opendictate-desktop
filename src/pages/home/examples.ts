// What can be asked for, and what comes of it.

import type { Status } from "../../lib/api";

export interface Example {
  id: string;
  name: string;
  to: string;
  subject: string;
  hello: string;
  /** What is selected. Empty: it writes something new. */
  text: string;
  asked: Status["words"];
  made: string;
}
/** What is said, and after a bar what is typed for it: "-" for nothing. */
export const words = (text: string): Status["words"] =>
  text.split(" ").map((w) => {
    const [said, typed = said] = w.split("|");
    return { said, typed: typed === "-" ? "" : typed, tight: false };
  });

const kate = { to: "Kate", hello: "Hi Kate," };
export const EXAMPLES: Example[] = [
  {
    id: "shorter",
    name: "Make this shorter",
    ...kate,
    subject: "The table",
    text: "Following our conversation earlier this week, I would like to kindly request that you send me the ten rows of the table at your earliest possible convenience.",
    asked: words("make this shorter and friendlier"),
    made: "Could you send me the ten rows today? Thank you!",
  },
  {
    id: "spanish",
    name: "Translate into Spanish",
    ...kate,
    subject: "The table",
    text: "Could you send me the ten rows today? Thank you!",
    asked: words("translate this into spanish"),
    made: "¿Podrías enviarme hoy las diez filas? ¡Gracias!",
  },
  {
    id: "list",
    name: "Turn it into a list",
    ...kate,
    subject: "Friday",
    text: "For Friday we need the numbers from Arjun, two tickets for Lisbon and a room for six people.",
    asked: words("turn this into a list"),
    made: "- The numbers from Arjun\n- Two tickets for Lisbon\n- A room for six people",
  },
  {
    id: "new",
    name: "Write a thank you note",
    to: "Support team",
    hello: "Hi all,",
    subject: "This week",
    text: "",
    asked: words("write a short thank you note"),
    made: "Thank you for the great work this week. Our customers have noticed it, too. Enjoy the weekend!",
  },
];
