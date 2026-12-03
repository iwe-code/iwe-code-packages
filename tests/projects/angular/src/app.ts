import { Component, Directive, Pipe, PipeTransform } from '@angular/core';
import { UserCard } from './user-card';
@Directive({ selector: '[highlight]', standalone: true })
export class Highlight {}
@Pipe({ name: 'caption', standalone: true })
export class Caption implements PipeTransform {
  transform(value: string) { return value.toUpperCase(); }
}
@Component({ selector: 'app-root', standalone: true, imports: [UserCard, Highlight, Caption], templateUrl: './app.html', styleUrl: './app.css' })
export class App {
  title = 'Ada';
  names = [this.title];
  select(name: string) { this.title = name; }
}
