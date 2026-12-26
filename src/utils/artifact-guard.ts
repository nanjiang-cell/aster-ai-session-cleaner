import type { Artifact, ArtifactKind } from '@/types';

const PROTECTED_PREFIXES = [
  'c:\\windows',
  'c:\\program files',
  'c:\\program files (x86)',
  'c:\\programdata',
  '\\.ssh\\',
  '\\.git\\',
];

/**
 * Client-side mirror of the built-in protection rules, used ONLY for display:
 * artifacts under protected system paths are shown as "已保护" and cannot be
 * checked. Attribution confidence is NOT a hard lock — the user decides via
 * the checkbox (checked = delete, unchecked = keep); the backend still
 * re-validates protection rules and in-use state at delete time.
 */
export function artifactProtectionReason(artifact: Artifact): string | null {
  const lower = artifact.path.toLowerCase();
  const protectedByRule =
    PROTECTED_PREFIXES.some((prefix) => lower.startsWith(prefix) || lower.includes(prefix)) ||
    lower.endsWith('\\.env') ||
    lower.includes('\\.env\\');
  if (protectedByRule) return '受保护目录/文件';
  return null;
}

export function isArtifactDeletable(artifact: Artifact): boolean {
  return artifactProtectionReason(artifact) === null;
}

export const ARTIFACT_KIND_LABEL: Record<ArtifactKind, string> = {
  document: '文档',
  image: '图片',
  code: '代码',
  data: '数据',
  archive: '压缩包',
  other: '其他',
};

/** Short format label: file extension (upper-case), falling back to kind label. */
export function artifactFormat(artifact: Artifact): string {
  const name = artifact.name;
  const dot = name.lastIndexOf('.');
  if (dot > 0 && dot < name.length - 1) return name.slice(dot + 1).toUpperCase();
  return ARTIFACT_KIND_LABEL[artifact.kind] ?? '其他';
}
