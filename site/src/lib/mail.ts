import type { Scene } from "./scenes";

export type Message = [from: string, subject: string, scene: Scene, time: string, unread?: boolean];

export const work: Message[] = [
  ["Priya", "Agenda for Thursday", "city", "10:42", true],
  ["Marcus", "Site visit photos", "site", "9:15", true],
  ["Lena", "New layout notes", "layout", "8:50"],
  ["Joon", "Keys for the studio", "studio", "Mon"],
];
export const home: Message[] = [
  ["Dad", "Train times for Sunday", "train", "9:58", true],
  ["Noor", "Dinner on Friday?", "dinner", "8:20"],
  ["Swim club", "Winter timetable", "pool", "Tue"],
  ["Oscar", "The lemon recipe", "lemons", "Sun"],
];
export const inbox: Message[] = [
  ["Ines", "The boat is fixed", "boat", "10:42", true],
  ["Tom", "Sunday lunch", "lunch", "9:15"],
  ["Maya", "Saturday’s market", "market", "Tue"],
  ["Grandma", "The jam", "jam", "Sun"],
];
