import { StyleSheet } from 'react-native-unistyles';

export const themes = {
  light: { colors: { primary: '#52428a', surface: '#ffffff' } },
  dark: { colors: { primary: '#c5b7ff', surface: '#161719' } },
};
export const breakpoints = { xs: 0, md: 640, lg: 1080 } as const;
type AppThemes = typeof themes;
type AppBreakpoints = typeof breakpoints;
declare module 'react-native-unistyles' {
  export interface UnistylesThemes extends AppThemes {}
  export interface UnistylesBreakpoints extends AppBreakpoints {}
}
StyleSheet.configure({ themes, breakpoints, settings: { initialTheme: 'light' } });
