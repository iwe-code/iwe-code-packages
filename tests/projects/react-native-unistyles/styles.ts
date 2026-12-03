import { StyleSheet as MakeStyles } from 'react-native-unistyles';
import './theme';
export const styles = MakeStyles.create((theme, rt) => ({
  card: {
    backgroundColor: theme.colors.surface,
    padding: { xs: 8, md: 16 },
    paddingTop: rt.insets.top,
    variants: { size: { small: { minHeight: 32 }, large: { minHeight: 56 } } },
  },
  title: (active: boolean) => ({ color: active ? theme.colors.primary : theme.colors.surface }),
}));
