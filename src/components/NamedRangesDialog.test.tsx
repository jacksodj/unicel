import { describe, expect, it, vi, beforeEach } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import NamedRangesDialog from './NamedRangesDialog';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

let createError: unknown = null;

beforeEach(() => {
  createError = null;
  invoke.mockReset();
  invoke.mockImplementation(async (command: string) => {
    switch (command) {
      case 'list_named_ranges':
        return [];
      case 'create_named_range':
        if (createError) throw createError;
        return null;
      default:
        throw `unexpected command ${command}`;
    }
  });
});

async function renderDialog() {
  render(<NamedRangesDialog isOpen onClose={() => {}} currentSheetIndex={2} />);
  return {
    name: await screen.findByRole('textbox', { name: 'Name' }),
    address: screen.getByRole('textbox', { name: 'Cell Address' }),
    create: screen.getByRole('button', { name: 'Create Named Range' }),
  };
}

describe('NamedRangesDialog', () => {
  it('states the naming rule the backend enforces', async () => {
    const { name } = await renderDialog();
    expect(name).toHaveAccessibleDescription(
      'Starts with a lowercase letter or underscore, then letters (either case), digits or underscores'
    );
  });

  it('leaves the name and address to the backend, sending them as typed', async () => {
    const { name, address, create } = await renderDialog();
    // The old dialog rejected `$B$2` and upper-cased the address itself.
    await userEvent.type(name, 'taxRate');
    await userEvent.type(address, '$b$2');
    await userEvent.click(create);

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith('create_named_range', {
        name: 'taxRate',
        sheetIndex: 2,
        cellAddress: '$b$2',
      })
    );
  });

  it('shows a rejected name under the name field', async () => {
    createError = { kind: 'invalid_input', message: 'Invalid name: Revenue' };
    const { name, address, create } = await renderDialog();
    await userEvent.type(name, 'Revenue');
    await userEvent.type(address, 'A1');
    await userEvent.click(create);

    const message = await screen.findByText('Invalid name: Revenue');
    expect(name).toHaveAttribute('aria-invalid', 'true');
    expect(name).toHaveAccessibleDescription(expect.stringContaining('Invalid name: Revenue'));
    expect(address).not.toHaveAttribute('aria-invalid');
    expect(message).toHaveAttribute('role', 'alert');

    // Typing again clears it.
    await userEvent.type(name, 'x');
    expect(screen.queryByText('Invalid name: Revenue')).not.toBeInTheDocument();
  });

  it('shows a taken name under the name field', async () => {
    createError = { kind: 'name_exists', message: 'Named range already exists: price' };
    const { name, address, create } = await renderDialog();
    await userEvent.type(name, 'price');
    await userEvent.type(address, 'A1');
    await userEvent.click(create);

    expect(await screen.findByText('Named range already exists: price')).toBeInTheDocument();
    expect(name).toHaveAttribute('aria-invalid', 'true');
  });

  it('shows a rejected address under the address field', async () => {
    createError = { kind: 'invalid_address', message: 'Invalid cell reference: 1A' };
    const { name, address, create } = await renderDialog();
    await userEvent.type(name, 'price');
    await userEvent.type(address, '1A');
    await userEvent.click(create);

    expect(await screen.findByText('Invalid cell reference: 1A')).toBeInTheDocument();
    expect(address).toHaveAttribute('aria-invalid', 'true');
    expect(address).toHaveAccessibleDescription('Invalid cell reference: 1A');
    expect(name).not.toHaveAttribute('aria-invalid');
  });

  it('shows any other error above the form', async () => {
    createError = { kind: 'sheet_not_found', message: 'Invalid sheet index: 2' };
    const { name, address, create } = await renderDialog();
    await userEvent.type(name, 'price');
    await userEvent.type(address, 'A1');
    await userEvent.click(create);

    expect(await screen.findByRole('alert')).toHaveTextContent('Invalid sheet index: 2');
    expect(name).not.toHaveAttribute('aria-invalid');
    expect(address).not.toHaveAttribute('aria-invalid');
  });
});

describe('NamedRangesDialog with an empty field', () => {
  it('sends it to the backend and shows its error under that field', async () => {
    createError = { kind: 'invalid_address', message: 'Invalid cell reference: ' };
    const { name, address, create } = await renderDialog();
    await userEvent.type(name, 'price');
    await userEvent.click(create);

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith('create_named_range', {
        name: 'price',
        sheetIndex: 2,
        cellAddress: '',
      })
    );
    expect(await screen.findByText('Invalid cell reference:')).toBeInTheDocument();
    expect(address).toHaveAttribute('aria-invalid', 'true');
    expect(screen.queryByText('Please enter both name and cell address')).not.toBeInTheDocument();
  });

  it('shows the backend error for an empty name under the name field', async () => {
    createError = { kind: 'invalid_input', message: 'Invalid name: ' };
    const { name, address, create } = await renderDialog();
    await userEvent.type(address, 'A1');
    await userEvent.click(create);

    expect(await screen.findByText('Invalid name:')).toBeInTheDocument();
    expect(name).toHaveAttribute('aria-invalid', 'true');
  });
});
