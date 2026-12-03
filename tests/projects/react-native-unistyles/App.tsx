import { Text, View } from 'react-native';
import { styles } from './styles';
export function Card() {
  styles.useVariants({ size: 'small' });
  return <View style={styles.card}><Text style={styles.title(true)}>Card</Text></View>;
}
