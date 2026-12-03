import { Platform, StyleSheet, type ImageStyle, type TextStyle, type ViewStyle } from 'react-native';

const container: ViewStyle = { paddingHorizontal: Platform.select({ ios: 16, android: 12, default: 8 }) };
const heading: TextStyle = { fontVariant: ['small-caps'], color: '#283348' };
const icon: ImageStyle = { resizeMode: 'contain' };
export const styles = StyleSheet.create({ container, title: heading, icon, active: { opacity: 1 } });
