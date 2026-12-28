// What somebody said in a week. All of it is made up.

export interface Spoken {
  at: string;
  app: string;
  text: string;
  /** What was said, where it wasn't the same. */
  as?: string;
  /** What was asked for, and of which text. */
  asked?: string;
  of?: string;
}

const on = (day: number, at: string, app: string, text: string, more: Partial<Spoken> = {}): Spoken => ({ at: `2025-12-${String(day).padStart(2, "0")}T${at}:00`, app, text, ...more });

export const WEEK: Spoken[] = [
  on(15, "15:18", "Mail", "Hi Ines, thanks for coming by on Friday. The format for the import is attached; a file from the old system with ten rows would be enough for us to try it out.", {
    as: "hi ines um thanks for coming by on thursday no friday the format for the import is attached a file from the old system with uh ten rows would be enough for us to try it out",
  }),
  on(15, "14:44", "Messages", "Running ten minutes late, please start without me."),
  on(15, "12:24", "Messages", "Could you look at the pull request when you have a moment? There is no hurry, tomorrow is fine.", { asked: "Make this sound less demanding", of: "Review my PR today please." }),
  on(15, "11:54", "Notes", "- Rebuild indexes on Sunday nights only\n- Write a runbook\n- Tell support before every maintenance"),
  on(15, "09:41", "Mail", "Good morning Peter, thank you for the photos of the office. We like the one with the big windows. Could we come and see it on Thursday or Friday afternoon? There would be three of us."),
  on(15, "08:52", "Messages", "Good morning! The coffee machine is broken, so I’m bringing some for everybody. Tell me what you’d like in the next five minutes."),

  on(14, "19:06", "Messages", "Yarın akşam yemeğe geliyor musunuz? Annem mantı yapacak."),
  on(14, "11:30", "Notes", "For the trip to Lisbon: the adapter, the good headphones, the blue jacket, and the book I have been carrying around since summer."),

  on(13, "17:20", "Messages", "We’re at the lake, the one behind the old mill. There is still space at the table, and the soup is hot. Come by!"),
  on(13, "10:12", "Safari", "What is the best time of the year to repot an olive tree, and how much bigger should the new pot be?"),

  on(12, "17:44", "Mail", "Hi Dana, yes, we can keep the old export until the end of March. After that it moves to the new format. I’ll send you a short guide in February, with pictures, so nobody has to guess."),
  on(12, "16:20", "Mail", "Dear Mr. Lopez, the two chairs arrived today, but one of them has a crack in the left armrest. I have attached a photo. Could you send us a new one?"),
  on(12, "15:05", "Notes", "The visit went well. They ship from three places and want one list for all of them. What they liked most was the search. What they missed was a way to see who changed a delivery, and when."),
  on(12, "11:02", "Mail", "Können wir das Gespräch auf Donnerstag um elf verschieben?", { asked: "To German", of: "Can we move the call to Thursday at eleven?" }),
  on(12, "10:31", "Safari", "The restore took 52 minutes, and most of that was copying. If we keep a warm copy in the second region, we should get below ten."),
  on(12, "09:15", "Messages", "The guests from Hanson are here at one. Could somebody put water and glasses in the big room?"),

  on(11, "18:02", "Notes", "Arjun would like to write more and fix less. He should take over the runbook in January, and Nora can share the night shifts with him. Talk to her first."),
  on(11, "15:24", "Calendar", "Two tickets for Lisbon, the early price ends on Friday."),
  on(11, "14:36", "Mail", "Hello everybody, the office is closed from the 24th of December until the 2nd of January. If something breaks, call the number at the bottom of this mail. One of us always has the phone. Enjoy the quiet days!"),
  on(11, "11:48", "Messages", "Could you send me the photos from last year? The one with the tram would be perfect for the invitation."),
  on(11, "09:20", "Mail", "Hi Sofia, thanks for asking. We’re seven people, everybody works from home two days a week, and on Wednesdays we eat together. If that sounds good to you, send me a few lines about what you like to build."),

  on(10, "16:50", "Mail", "Hi Sarah, the invoice for November is attached. We changed our bank in October, so please use the new account number at the bottom of the page. The old one works until the end of the year."),
  on(10, "15:12", "Notes", "Ideas for the start page: say what it does in one sentence, show it working, and put the price where people look for it. Nobody reads the long text in the middle. I didn’t, either."),
  on(10, "13:30", "Messages", "Lunch was great, thank you for cooking! Could you share the recipe with the lentils?"),
  on(10, "11:11", "Mail", "Good morning, we would like to book the room for twelve people on the 20th of January, from nine to five, with a projector and a vegetarian lunch for four. Is that possible, and what would it cost?"),
  on(10, "09:36", "Messages", "The train is fifteen minutes late again. Could you begin with the numbers? I’ll join from my phone."),
  on(10, "08:58", "Notes", "Ask Lena how she handled angry customers at the payroll company, which tools she would miss, and when she could start."),

  on(9, "17:15", "Mail", "Hi Tim, I read your draft on the train and I like it a lot. The beginning is strong. The part about prices could be shorter, and I would end with the story about the bakery, because that is what people remember."),
  on(9, "14:20", "Messages", "Found your keys, they were under the blue folder. I’ll leave them at the front desk."),
  on(9, "12:02", "Safari", "Thank you for this, it saved my afternoon. In version four the setting moved to the second tab, in case somebody else is looking for it."),
  on(9, "10:40", "Notes", "Every new customer gets a call in the first week. Not to sell anything, only to see where they get stuck. We write it down in the same place, so that Priya finds it."),
  on(9, "09:10", "Mail", "Could you send me the signed contract by Thursday? Thank you!", { asked: "Make this shorter", of: "As discussed during our call last week, I would like to kindly ask you to send me the signed contract at your earliest convenience, but no later than Thursday." }),
];
