import createBadge, { type BadgeOptions, labelBadge } from '@/badges';

const options: BadgeOptions = { title: 'Developer' };
const badge = createBadge(options);
export const label = labelBadge(badge);
