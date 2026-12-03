import { registerRootComponent } from 'expo';
import { Text } from 'react-native';
import { styles } from './styles';
export default function App() { return <Text style={styles.heading}>Expo</Text>; }
registerRootComponent(App);
