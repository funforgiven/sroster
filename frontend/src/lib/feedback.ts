export const feedbackCategories = {
  incorrect: "Something here is wrong",
  missing: "Something is missing",
  idea: "An idea for the site",
  problem: "The site misbehaved",
  translation: "A translation",
  other: "Something else",
};

export type FeedbackCategory = keyof typeof feedbackCategories;
