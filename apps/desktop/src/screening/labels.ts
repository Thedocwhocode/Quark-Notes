// The words the vault writes into the screening's exports (the PRISMA
// diagram and the CSV), taken from the window's language: Rust draws and
// writes the files, the window only lends the words. The diagram on screen
// uses the same words, so the picture saved is the one the person saw.
//
// Analogy: a form printed in the office's language. The office (Rust)
// fills in the numbers; the window hands it the printed headings.
import type { I18n } from "../i18n";
import type { PrismaLabels, ScreeningLabels } from "../lib/types";

/** The PRISMA 2020 diagram's words in the window's language. */
export function prismaLabels(t: I18n["t"]): PrismaLabels {
  return {
    identification: t("screening:prisma_identification"),
    screening: t("screening:prisma_screening"),
    includedPhase: t("screening:prisma_included_phase"),
    identified: t("screening:prisma_identified"),
    databases: t("screening:prisma_databases"),
    removed: t("screening:prisma_removed"),
    duplicates: t("screening:prisma_duplicates"),
    screened: t("screening:prisma_screened"),
    excluded: t("screening:prisma_excluded"),
    sought: t("screening:prisma_sought"),
    notRetrieved: t("screening:prisma_not_retrieved"),
    assessed: t("screening:prisma_assessed"),
    reportsExcluded: t("screening:prisma_reports_excluded"),
    noReason: t("screening:prisma_no_reason"),
    included: t("screening:prisma_included"),
    pending: t("screening:prisma_pending"),
  };
}

/** The CSV's headings and words in the window's language. */
export function csvLabels(t: I18n["t"]): ScreeningLabels {
  return {
    article: t("matrix:col_article"),
    key: t("matrix:col_key"),
    year: t("matrix:col_year"),
    doi: t("matrix:col_doi"),
    sources: t("screening:csv_sources"),
    duplicate: t("screening:csv_duplicate"),
    titleAbstract: t("screening:stage_ta"),
    fullText: t("screening:stage_ft"),
    reason: t("screening:csv_reason"),
    include: t("screening:outcome_include"),
    exclude: t("screening:outcome_exclude"),
    maybe: t("screening:outcome_maybe"),
    missing: t("screening:outcome_missing"),
    conflict: t("screening:outcome_conflict"),
    pending: t("screening:outcome_pending"),
    yes: t("screening:csv_yes"),
  };
}
