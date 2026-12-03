/** @jsxImportSource @emotion/react */
import { css as rule, type Theme } from '@emotion/react';
import styled from '@emotion/styled';
import './theme';
export const container = (theme: Theme) => rule({ color: theme.colors.primary });
export const focus = rule`outline-offset: 3px;`;
export const Panel = styled.section`
  background-color: ${props => props.theme.colors.surface};
  &:hover { border-color: navy; }
`;
export function Label() { return <span css={theme => ({ color: theme.colors.primary })}>Hello</span>; }
