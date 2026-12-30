export type Message = [from: string, subject: string, preview: string, time: string, unread?: boolean];

export const work: Message[] = [
  ["Priya", "Agenda for Thursday", "I moved lunch to one.", "10:42", true],
  ["Marcus", "Photos from the site visit", "The light was good.", "9:15", true],
  ["Lena", "Notes on the new layout", "Two small things.", "8:50"],
  ["Accounts", "October invoice", "Paid, thank you.", "Tue"],
  ["Joon", "Keys for the studio", "They’re with Priya.", "Mon"],
];
export const home: Message[] = [
  ["Dad", "Train times for Sunday", "I’ll wait on platform 2.", "9:58", true],
  ["Noor", "Dinner on Friday?", "I’m making the lentils.", "8:20"],
  ["Library", "Your book is in", "We’ll keep it a week.", "Tue"],
  ["Swim club", "Winter timetable", "Same pool, new hours.", "Mon"],
  ["Oscar", "The recipe you asked for", "More lemon than you think.", "Sun"],
];
export const inbox: Message[] = [
  ["Ines", "The boat is fixed", "Come on Saturday.", "10:42", true],
  ["Tom", "Sunday lunch", "Bring the good chairs.", "9:15"],
  ["Maya", "Photos from the market", "You’re in two of them.", "Tue"],
  ["Choir", "Rehearsal is at seven", "Same room as last time.", "Mon"],
  ["Grandma", "The jam", "Three jars are yours.", "Sun"],
];
