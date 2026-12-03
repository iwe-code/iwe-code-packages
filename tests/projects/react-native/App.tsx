import { Image, Text, View } from 'react-native';
import { styles } from './styles';

export function Label({ active }: { active: boolean }) {
  return <View style={[styles.container, active && styles.active]}>
    <Text style={styles.title}>Details</Text>
    <Image style={styles.icon} source={{ uri: 'asset:/logo' }} />
  </View>;
}
