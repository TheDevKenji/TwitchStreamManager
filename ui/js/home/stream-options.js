// Choices offered in Home > Stream Info.

// [code Twitch expects, name shown]
export const LANGUAGES = [
  ["en", "English"], ["id", "Bahasa Indonesia"], ["ms", "Bahasa Melayu"], ["ca", "Català"], ["da", "Dansk"],
  ["de", "Deutsch"], ["es", "Español"], ["fr", "Français"], ["it", "Italiano"], ["hu", "Magyar"],
  ["nl", "Nederlands"], ["no", "Norsk"], ["pl", "Polski"], ["pt", "Português"], ["ro", "Română"],
  ["sk", "Slovenčina"], ["fi", "Suomi"], ["sv", "Svenska"], ["tl", "Tagalog"], ["vi", "Tiếng Việt"],
  ["tr", "Türkçe"], ["cs", "Čeština"], ["el", "Ελληνικά"], ["bg", "Български"], ["ru", "Русский"],
  ["uk", "Українська"], ["ar", "العربية"], ["hi", "हिन्दी"], ["th", "ภาษาไทย"], ["zh", "中文"],
  ["ja", "日本語"], ["ko", "한국어"], ["other", "Other"],
];

// `auto` = Twitch switches it on or off itself from the category, so it can't be changed here.
export const LABELS = [
  { id: "MatureGame", name: "Mature-rated Games", auto: true },
  { id: "SexualThemes", name: "Sexual Themes" },
  { id: "DrugsIntoxication", name: "Drugs, Intoxication, or Excessive Tobacco Use" },
  { id: "ViolentGraphic", name: "Violent and Graphic Depictions" },
  { id: "Gambling", name: "Gambling" },
  { id: "ProfanityVulgarity", name: "Significant Profanity or Vulgarity" },
  { id: "DebatedSocialIssuesAndPolitics", name: "Politics and Sensitive Social Issues" },
];

export const TITLE_MAX = 140;
export const TAGS_MAX = 10;
export const TAG_LENGTH = 25;

export const LINKS = {
  labels: "https://help.twitch.tv/s/article/content-classification-labels",
  branded: "https://help.twitch.tv/s/article/branded-content-policy",
  terms: "https://www.twitch.tv/p/legal/terms-of-service/",
};
