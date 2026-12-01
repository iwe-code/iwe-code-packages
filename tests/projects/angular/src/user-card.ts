import { Component, Input } from '@angular/core';
@Component({ selector: 'user-card', standalone: true, template: '{{ displayName }}' })
export class UserCard { @Input() displayName = ''; }
