import { Component } from '@angular/core';
import { UserCard } from './user-card';
@Component({ selector: 'app-root', standalone: true, imports: [UserCard], templateUrl: './app.html' })
export class App { title = 'Ada'; }
