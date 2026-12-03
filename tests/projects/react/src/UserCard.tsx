export interface UserCardProps {
  /** Name shown to visitors. */
  displayName: string;
}
export function UserCard(props: UserCardProps) { return <span>{props.displayName}</span>; }
