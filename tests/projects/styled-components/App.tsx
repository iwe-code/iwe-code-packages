import styled, { css as rules, styled as namedStyle } from 'styled-components';
import './theme';
export const spacing = rules`padding: 8px;`;
export const Button = styled.button`
  color: ${props => props.theme.colors.accent};
  &:hover { background-color: white; }
`;
export const Caption = namedStyle.span`font-weight: 500;`;
export const regular = `background-color: white`;
