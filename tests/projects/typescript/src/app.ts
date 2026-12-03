import { profile } from '@/profile';
console.log(profile.displayName);
import { PlainFormatter, displayName, type Formatter } from './contract';
const service: Formatter = new PlainFormatter();
service.format(displayName('Ada', 42));
