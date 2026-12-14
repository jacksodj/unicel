import type { BugReportPayload } from '../api/dtos';

/** The `mailto:` link for a prepared bug report (`prepare_bug_report`). */
export function bugReportMailto(payload: BugReportPayload): string {
  const subject = encodeURIComponent(payload.subject);
  const body = encodeURIComponent(payload.body);
  return `mailto:${payload.recipient}?subject=${subject}&body=${body}`;
}
