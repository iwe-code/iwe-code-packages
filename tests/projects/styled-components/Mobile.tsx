import mobile from 'styled-components/native';
import './theme';
export const Card = mobile.View`
  background-color: ${props => props.theme.colors.surface};
  padding-top: 12px;
`;
