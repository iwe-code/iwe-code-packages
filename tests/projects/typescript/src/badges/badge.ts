export interface BadgeOptions {
  title: string;
}

export default function createBadge(options: BadgeOptions) {
  return { title: options.title };
}

export function formatBadge(options: BadgeOptions) {
  return options.title;
}
