import { makeTitle } from './makeTitle';
export const Legacy = () => <h2>{makeTitle('Ada')}</h2>;
import { UserCard } from './UserCard';
const unrelated = { displayName: 'Independent' };
export const Profile = () => <UserCard displayName={unrelated.displayName} />;
