import { Component, inject, input, output } from '@angular/core';
import { OsWindowService } from '../../core/os-window/os-window.service';
import { WindowControlsName } from '../../core/ipc/ipc.service';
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
  protected readonly hasClientControls = this.osWindowService.hasClientControls;

  public readonly designSystemOpen = input(false);
  public readonly toggleDesignSystem = output<void>();

  protected async minimizeWindow(): Promise<void> {
    await this.osWindowService.minimizeWindow();
  }

  protected async toggleMaximizeWindow(): Promise<void> {
    await this.osWindowService.toggleMaximizeWindow();
  }

  protected async closeWindow(): Promise<void> {
    await this.osWindowService.closeWindow();
  }

  protected controlOrder(control: WindowControlsName): number {
    return this.osWindowService.controlOrder(control) * 2;
  }

  protected designSystemOrder(): number {
    return this.controlOrder('minimize') + (this.controlsOnLeft() ? 1 : -1);
  }

  protected controlsOnLeft(): boolean {
    return this.osWindowService.controlsOnLeft();
  }
}
