import { Text } from 'react-native';
import { useStyles } from 'react-native-unistyles';
import { sheet } from './styles';
export function Heading() {
  const { styles } = useStyles(sheet);
  return <Text style={styles.title}>Title</Text>;
}
