export type Question = {
  /** Its address on the website, so it stays when the words change. */
  id: string;
  question: string;
  /** Three sentences at most, with *asterisks* around the name of a control, as it appears. */
  answer: string;
};

export type Topic = { title: string; questions: Question[] };

/** What islnd's help and the website both show. It has no word that British English spells another way. */
export const topics: Topic[] = [
  {
    title: "Making apps",
    questions: [
      {
        id: "make-an-app",
        question: "How do I make an app?",
        answer:
          "Click *New app*, or *Other website* if it's your first. Type the website's address, then click *Make app*. islnd fills in a name and an icon, and the app goes to your Applications folder like any other.",
      },
      {
        id: "name-and-icon",
        question: "How do I change an app's name or icon?",
        answer:
          "Choose *Settings…* in the app's own menu, or in the one behind the three dots beside its name in islnd. Type another name or click *Change icon*, then click *Save*. An open app has to quit first, so the button then says *Quit and save*.",
      },
      {
        id: "icon-files",
        question: "What can I use as an icon?",
        answer:
          "The site's own icon, a symbol, a letter or an image of yours. A PNG, JPEG or WebP can be up to 3\u00a0MB and 4,096 pixels on each side. An SVG or ICO can be up to 1\u00a0MB, and an ICNS up to 10\u00a0MB.",
      },
      {
        id: "updates",
        question: "How do my apps get updates?",
        answer:
          "They come with islnd, which looks for a new version once a day when you open it, an hour later if GitHub gave no answer, and when you choose *Check for Updates…* in the islnd menu. It shows what is new and installs nothing until you click *Install and relaunch*. The new islnd then updates the apps you made, an open one after you quit it, and you stay signed in.",
      },
      {
        id: "delete-an-app",
        question: "What happens when I delete an app?",
        answer:
          "The app moves to the Trash, and its login and everything else the website stored on this Mac are removed. Your account on the website and the files you downloaded stay. To delete one, choose *Delete…* in the menu behind the three dots beside its name.",
      },
    ],
  },
  {
    title: "Signing in and privacy",
    questions: [
      {
        id: "own-login",
        question: "Why do I have to sign in again in each app?",
        answer:
          "Each app keeps its own login, apart from your browser and your other apps. Clearing Safari doesn't sign you out of an app. You can also make two apps for one website and use a different account in each.",
      },
      {
        id: "where-logins-are",
        question: "Where are my logins kept?",
        answer:
          "On this Mac, in your Library folder, with a separate place for each app. islnd doesn't encrypt them, so another program running on your Mac could read them. Only install software you trust.",
      },
      {
        id: "what-islnd-sees",
        question: "Does islnd see or send what I do?",
        answer:
          "islnd has no account and no tracking, and it doesn't collect your passwords or what you do on a page. It goes online to ask a site for its name and icon, to ask GitHub for new versions of islnd, and to download the lists it blocks ads with from easylist.to, also while islnd is closed. The websites you use see your visits, as in a browser, and macOS may check addresses for known fraud.",
      },
      {
        id: "what-github-sees",
        question: "What does GitHub learn when islnd looks for updates?",
        answer:
          "Your IP address, as with any website you visit, and that islnd is asking. It isn't told which version you have, which apps you made or which websites you use. If islnd should only ask when you want it to, turn off *Check for Updates Automatically* in the islnd menu.",
      },
      {
        id: "passkeys",
        question: "Can I sign in with a passkey or a security key?",
        answer:
          "No. macOS only lets approved browsers use passkeys, and security keys may not work either. If the site offers another way to sign in, such as a password or a code, use that.",
      },
      {
        id: "clear-data",
        question: "How do I clear what a website stored?",
        answer:
          "Click *Clear data…* in the app's settings in islnd. This signs you out, removes everything the website stored on this Mac and forgets the open tabs. The app stays.",
      },
    ],
  },
  {
    title: "Inside an app",
    questions: [
      {
        id: "links",
        question: "Where do links open?",
        answer:
          "Links to websites stay in the app, also when they lead to another site. A link meant for another app, such as an email address, asks you first. *Open in Browser* in the File menu shows the page in your browser instead.",
      },
      {
        id: "tabs",
        question: "What changes when I turn tabs off?",
        answer:
          "With *Tabs* on, Command-T opens a tab and links can open in new ones. With it off, a link that would open a new tab opens in the same window, and *Back* returns to where you were. Some windows, such as those for signing in, still open.",
      },
      {
        id: "getting-around",
        question: "How do I go back, go home or find something?",
        answer:
          "The toolbar has buttons for back, forward and home, and Command-F finds words on the page. Command-L lets you type or paste another address. With *Toolbar* off, all of this is still in the menu bar.",
      },
      {
        id: "notifications",
        question: "How do I get notifications and an unread count?",
        answer:
          "In the app's settings in islnd, turn on *Notifications*, or *Unread count* for a number on the icon in the Dock, then click *Save*. Open the app, and allow notifications when macOS asks. Both only work while the app is open, but you can close its window.",
      },
      {
        id: "ads-and-trackers",
        question: "Does islnd block ads and trackers?",
        answer:
          "Yes, unless you turn off *Block ads and trackers* in an app's settings. A shield in the toolbar shows that it's working. Some ads still come through, such as those in YouTube videos and a site's own, like Gmail's.",
      },
      {
        id: "cookie-banners",
        question: "Does islnd answer cookie banners?",
        answer:
          "With *Reject cookie banners* on in an app's settings, islnd presses the button that rejects, once, on the banners it knows. It never accepts and never opens a banner's choices. A banner stays if it has no such button, or if saying no costs money.",
      },
      {
        id: "camera-and-microphone",
        question: "Can a website use my camera or microphone?",
        answer:
          "Only if you allow it. You're asked when a website wants to use them. To change what an app may use later, open System Settings, then Privacy & Security.",
      },
      {
        id: "downloads",
        question: "Where do downloads go?",
        answer:
          "To your Downloads folder. The toolbar shows the file's name, and for a few seconds after it's saved, *Show* takes you to it in the Finder. If a website wants to download several files at once, you're asked first.",
      },
      {
        id: "extensions",
        question: "Can I use browser extensions?",
        answer: "No, apps made with islnd don't support them. Blocking ads and trackers is built in.",
      },
    ],
  },
  {
    title: "When something doesn't work",
    questions: [
      {
        id: "site-looks-broken",
        question: "A website looks broken. What can I do?",
        answer:
          "Press Command-R to load the page again. If that doesn't help, click the shield in the toolbar, then *Turn Off for This App*, as blocking ads can break a page. If you see no shield, look for *Block ads and trackers* in the app's settings in islnd, where you can also turn it back on.",
      },
      {
        id: "no-notifications",
        question: "Why don't I get notifications?",
        answer:
          "If *Notifications* or *Unread count* can't be turned on, use the app for a bit first, as islnd has to see the website use them. Check that notifications are also on in the website's own settings. If macOS is blocking them, click *Open System Settings…* below the switch and allow them there.",
      },
    ],
  },
];
