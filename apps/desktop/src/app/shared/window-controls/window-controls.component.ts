import { Component, computed, inject, input, output } from '@angular/core';
import { OsWindowService } from '../../core/os-window/os-window.service';
import { WindowControlsName, WindowControlsSide } from '../../core/ipc/ipc.service';
import { LanguageService } from '../../core/i18n/language.service';

@Component({
  imports: [],
  selector: 'app-window-controls',
  styleUrl: './window-controls.css',
  templateUrl: './window-controls.html',
})
export class WindowControlsComponent {
  private readonly osWindowService = inject(OsWindowService);

  protected readonly language = inject(LanguageService);
  protected readonly isDebugBuild = this.osWindowService.isDebugBuild;

  protected readonly controls = computed(() => this.osWindowService.controlsFor(this.side()));

  public readonly designSystemOpen = input(false);
  public readonly toggleDesignSystem = output<void>();
  public readonly side = input.required<WindowControlsSide>();

  protected async activate(control: WindowControlsName): Promise<void> {
    switch (control) {
      case 'minimize':
        return this.osWindowService.minimizeWindow();
      case 'maximize':
        return this.osWindowService.toggleMaximizeWindow();
      case 'close':
        return this.osWindowService.closeWindow();
    }
  }
}
