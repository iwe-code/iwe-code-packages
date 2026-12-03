import { Component, Input, input, output } from '@angular/core';
@Component({ selector: 'user-card', standalone: true, template: '{{ displayName }} {{ rank() }}', styles: ['button { box-sizing: border-box; }'] })
export class UserCard {
  @Input() displayName = '';
  rank = input(0);
  selected = output<string>();
}
