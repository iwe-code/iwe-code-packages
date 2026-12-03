export interface Formatter { format(value: string): string }
export class PlainFormatter implements Formatter {
  format(value: string) { return value; }
}
export function displayName(name: string, age: number) { return name + age; }
