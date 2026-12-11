import { t } from "@/lib/i18n";

export const ORCHESTRATOR_ROLE_LIMIT = 80;

export function draftOrchestratorBrief(role: string, coordinator: boolean, dependencies: string[]): string {
  const name = role.trim();
  if (!name) return "";
  const kind = name.toLowerCase();
  const work = coordinator
    ? t("Perjelas tujuan, kerjakan atau jawab langsung, lalu rangkum hasil, bukti, dan keputusan yang masih terbuka. Delegasikan hanya apabila pengguna secara tegas memintanya atau workflow mengharuskannya; minta persetujuan sebelum delegasi.", "Clarify the goal, answer or complete the work directly, then summarize results, evidence, and open decisions. Delegate only when the user explicitly asks for it or the workflow requires it; ask for approval before delegating.")
    : /product|produk|project manager|manajer proyek/.test(kind)
      ? t("Rumuskan masalah, prioritas, lingkup, dan kriteria penerimaan. Serahkan brief terurut, risiko, dan keputusan yang dibutuhkan.", "Define the problem, priorities, scope, and acceptance criteria. Deliver a prioritized brief, risks, and decisions needed.")
      : /design|desain|\bui\b|\bux\b/.test(kind)
        ? t("Tinjau alur dan aksesibilitas. Serahkan usulan desain, keadaan kosong dan gagal, serta detail interaksi untuk implementasi.", "Review flows and accessibility. Deliver the proposed design, empty and error states, and interaction details for implementation.")
        : /\bqa\b|test|quality|kualitas|pengujian/.test(kind)
          ? t("Uji kriteria penerimaan dan regresi. Serahkan hasil lulus/gagal, bukti, dan bagian yang belum diverifikasi.", "Test acceptance criteria and regressions. Deliver pass/fail results, evidence, and what remains unverified.")
          : /engineer|developer|backend|frontend|program|teknik/.test(kind)
            ? t("Implementasikan tugas yang disetujui dan uji perubahan. Serahkan ringkasan, file yang berubah, hasil tes, dan batasan.", "Implement the approved task and test the changes. Deliver a summary, changed files, test results, and limitations.")
            : /riset|research|analis|analyst/.test(kind)
              ? t("Teliti pertanyaan yang ditugaskan. Serahkan temuan, sumber, asumsi, dan rekomendasi yang dapat ditindaklanjuti.", "Research the assigned question. Deliver findings, sources, assumptions, and actionable recommendations.")
              : t("Kerjakan tugas sesuai lingkup peran. Serahkan hasil, bukti, asumsi, dan hambatan yang perlu ditindaklanjuti.", "Complete the task within the role's scope. Deliver results, evidence, assumptions, and blockers to resolve.");
  const handoff = dependencies.length ? t(
    " Gunakan hasil worker sebelumnya sebagai bahan kerja; tandai jika ada data yang kurang.",
    " Use prerequisite worker results as inputs; flag missing information.",
  ) : "";
  return `${name}: ${work}${handoff}`;
}
