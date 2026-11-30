/**
 * Cómo lee el examen un número escrito a mano (#910): con el formato de las preguntas, coma
 * decimal y punto de miles opcional. Antes, "11.640" se mandaba como 11,64.
 */
import { fireEvent, render, screen, within } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import { AcademyQuiz } from '@/components/ui/academy-quiz'
import { numberAnswer } from '@/lib/quiz-number'
import type { Lesson } from '@/lib/academy-contracts'

describe('numberAnswer', () => {
  it.each([
    ['11.640', '11640'],
    ['12.870', '12870'],
    ['1.875', '1875'],
    ['6.038,2', '6038.2'],
    ['11640', '11640'],
    ['1,17', '1.17'],
    ['-1,5', '-1.5'],
    ['-0,94', '-0.94'],
    ['0.225', '0.225'],
    ['0,1125', '0.1125'],
    ['1.17', '1.17'],
    ['6038.2', '6038.2'],
    ['1.2658', '1.2658'],
    [' 25 000 ', '25000'],
    ['-81,90', '-81.90'],
  ])('%s → %s', (text, value) => {
    expect(numberAnswer(text)).toBe(value)
  })

  it.each(['uno', '1,2,3', '1.2.3,4', '6.03,2', '', ','])('%s no es un número', (text) => {
    expect(numberAnswer(text)).toBeNull()
  })
})

describe('el examen muestra cómo leyó un número con punto', () => {
  const lesson = {
    id: '7.4',
    title: 'Límites',
    objective: '',
    doc: null,
    unlocks: [],
    exam: {
      kind: 'quiz',
      ready: true,
      replay_kind: null,
      questions: [
        { id: '7.4.1', kind: 'number', prompt: '¿Con qué capital?', options: [], unit: '€' },
      ],
    },
  } as unknown as Lesson

  it('«11.640» se lee 11640; «1.17» se lee 1,17', () => {
    render(<AcademyQuiz lesson={lesson} version="v" />)
    const field = screen.getByRole('textbox', { name: /Respuesta/ })
    fireEvent.change(field, { target: { value: '11.640' } })
    expect(screen.getByText('se lee 11640')).toBeInTheDocument()
    fireEvent.change(field, { target: { value: '1.17' } })
    expect(screen.getByText('se lee 1,17')).toBeInTheDocument()
    fireEvent.change(field, { target: { value: '11640' } })
    expect(within(screen.getByRole('form')).queryByText(/se lee/)).toBeNull()
  })
})
