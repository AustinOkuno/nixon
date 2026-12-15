import type { AppCategory, StyleSettings, Tone } from "./types";

export const TONES: Tone[] = ["formal", "casual", "very-casual", "excited"];

export const TONE_LABELS: Record<Tone, string> = {
  formal: "Formal",
  casual: "Casual",
  "very-casual": "Very casual",
  excited: "Excited",
};

export const TONE_HINTS: Record<Tone, string> = {
  formal: "Full punctuation",
  casual: "Lighter punctuation",
  "very-casual": "lowercase, like texting",
  excited: "Upbeat, with a “!”",
};

export type StyleKey = keyof StyleSettings;

export const STYLE_CATEGORIES: { key: StyleKey; label: string; hint: string }[] = [
  { key: "personal", label: "Personal messages", hint: "WhatsApp, Signal, Discord, Telegram" },
  { key: "work", label: "Work messages", hint: "Slack, Teams, Linear, Jira" },
  { key: "email", label: "Email", hint: "Gmail, Outlook, Thunderbird" },
  { key: "other", label: "Everything else", hint: "Any other text field" },
];

export const CATEGORY_LABELS: Record<AppCategory, string> = {
  "personal-message": "Personal message",
  "work-message": "Work message",
  email: "Email",
  code: "Code",
  "ai-chat": "AI chat",
  document: "Document",
  other: "Other",
};

const EXAMPLES: Record<StyleKey, Record<Tone, string>> = {
  personal: {
    formal: "Hey, are you still up for dinner tonight? I can book a table for eight.",
    casual: "Hey, are you still up for dinner tonight? I can book a table for eight",
    "very-casual": "hey are you still up for dinner tonight i can book a table for eight",
    excited: "Hey, are you still up for dinner tonight? I can book a table for eight!",
  },
  work: {
    formal: "The build is green again. I will merge the release branch after lunch.",
    casual: "The build is green again, I'll merge the release branch after lunch",
    "very-casual": "build is green again, merging the release branch after lunch",
    excited: "The build is green again! I'll merge the release branch after lunch.",
  },
  email: {
    formal: "Hi Maria,\n\nThank you for the update. Thursday at 3 pm works well for me.\n\nBest,\nAustin",
    casual: "Hi Maria,\n\nThanks for the update, Thursday at 3 pm works for me\n\nAustin",
    "very-casual": "hi maria, thanks for the update, thursday at 3 works for me",
    excited: "Hi Maria,\n\nThanks so much for the update! Thursday at 3 pm works great for me.\n\nAustin",
  },
  other: {
    formal: "Remember to renew the domain before Friday.",
    casual: "Remember to renew the domain before Friday",
    "very-casual": "remember to renew the domain before friday",
    excited: "Remember to renew the domain before Friday!",
  },
};

export function toneExample(category: StyleKey, tone: Tone): string {
  return EXAMPLES[category][tone];
}
