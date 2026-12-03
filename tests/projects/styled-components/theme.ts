import 'styled-components';
export const theme = { colors: { accent: '#7456aa', surface: '#ffffff' } };
type Palette = typeof theme;
declare module 'styled-components' {
  export interface DefaultTheme extends Palette {}
}
declare module 'styled-components/native' {
  export interface DefaultTheme extends Palette {}
}
