import '@emotion/react';
export const theme = { colors: { primary: '#363256', surface: '#fcfcff' } };
type Palette = typeof theme;
declare module '@emotion/react' {
  export interface Theme extends Palette {}
}
